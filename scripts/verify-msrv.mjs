const declaredMsrv = '1.88.0';

function packageIsLocked(lockfile, name, version) {
  const escapedName = name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const escapedVersion = version.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return new RegExp(`\\[\\[package\\]\\]\\s+name = "${escapedName}"\\s+version = "${escapedVersion}"`, 'm').test(lockfile);
}

function jobBlock(workflow, jobName) {
  const jobs = `${workflow.match(/^jobs:[ \t]*\r?\n([\s\S]*)$/m)?.[1] ?? ''}\n  __end__:\n`;
  return jobs.match(new RegExp(`^  ${jobName}:[ \\t]*\\r?\\n([\\s\\S]*?)(?=^  [A-Za-z0-9_-]+:[ \\t]*$)`, 'm'))?.[1] ?? '';
}

function runCommands(job) {
  const lines = job.split(/\r?\n/);
  const commands = [];
  for (let index = 0; index < lines.length; index += 1) {
    const step = lines[index].match(/^(?:      - run|        run):\s*(.*)$/);
    if (!step) continue;
    if (!/^[|>]/.test(step[1])) {
      commands.push(step[1].trim());
      continue;
    }
    for (index += 1; index < lines.length; index += 1) {
      const line = lines[index];
      if (/^      - /.test(line) || /^    [A-Za-z0-9_-]+:\s*$/.test(line)) {
        index -= 1;
        break;
      }
      const command = line.trim();
      if (command && !command.startsWith('#')) commands.push(command);
    }
  }
  return commands;
}

function toolchain(job) {
  return job.match(/^          toolchain:\s*([^\s#]+)\s*$/m)?.[1];
}

function hasLockedCargoCommand(commands, verb) {
  const escapedManifest = 'src-tauri\\/Cargo\\.toml';
  return commands.some((command) => new RegExp(`^cargo ${verb} --manifest-path ${escapedManifest} --locked(?: --lib)?$`).test(command));
}

export function validateMsrvAlignment({ cargoToml, cargoLock, ciWorkflow, releaseWorkflow, readme }) {
  const cargoMsrv = cargoToml.match(/^rust-version\s*=\s*"([^"]+)"/m)?.[1];
  if (cargoMsrv !== declaredMsrv) {
    return { ok: false, error: `Cargo MSRV must be ${declaredMsrv}, found ${cargoMsrv ?? 'missing'}` };
  }

  const msrvJob = jobBlock(ciWorkflow, 'msrv');
  const msrvCommands = runCommands(msrvJob);
  if (toolchain(msrvJob) !== declaredMsrv || !hasLockedCargoCommand(msrvCommands, 'check') ||
      !hasLockedCargoCommand(msrvCommands, 'build')) {
    return { ok: false, error: 'CI msrv job must use the declared toolchain and real locked check and build commands' };
  }

  const platformJob = jobBlock(ciWorkflow, 'platform-compile');
  if (toolchain(platformJob) !== declaredMsrv || !/ubuntu-latest/.test(platformJob) || !/macos-latest/.test(platformJob) ||
      !hasLockedCargoCommand(runCommands(platformJob), 'check')) {
    return { ok: false, error: 'CI platform-compile job must use the declared toolchain and check Linux and macOS with the lockfile' };
  }

  const releaseJob = jobBlock(releaseWorkflow ?? '', 'bundle');
  if (toolchain(releaseJob) !== declaredMsrv ||
      !hasLockedCargoCommand(runCommands(releaseJob), 'check')) {
    return { ok: false, error: 'release workflow must use the declared MSRV and a locked Cargo check' };
  }

  const documentedMsrv = readme.match(/^- Rust ([0-9]+\.[0-9]+)\+/m)?.[1];
  if (documentedMsrv !== declaredMsrv.slice(0, declaredMsrv.lastIndexOf('.'))) {
    return { ok: false, error: `README must document Rust ${declaredMsrv.slice(0, declaredMsrv.lastIndexOf('.'))}+` };
  }

  // These locked versions are the reason the old 1.77 claim cannot be retained.
  // A lockfile update that changes one of them requires a fresh MSRV audit.
  for (const [name, version] of [['time', '0.3.55'], ['plist', '1.10.1'], ['icu_collections', '2.3.0']]) {
    if (!packageIsLocked(cargoLock, name, version)) {
      return { ok: false, error: `Cargo.lock no longer contains audited ${name} ${version}` };
    }
  }

  return { ok: true, msrv: declaredMsrv };
}
