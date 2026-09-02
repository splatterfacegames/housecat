const declaredMsrv = '1.88.0';

function packageIsLocked(lockfile, name, version) {
  const escapedName = name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const escapedVersion = version.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return new RegExp(`\\[\\[package\\]\\]\\s+name = "${escapedName}"\\s+version = "${escapedVersion}"`, 'm').test(lockfile);
}

export function validateMsrvAlignment({ cargoToml, cargoLock, ciWorkflow, releaseWorkflow, readme }) {
  const cargoMsrv = cargoToml.match(/^rust-version\s*=\s*"([^"]+)"/m)?.[1];
  if (cargoMsrv !== declaredMsrv) {
    return { ok: false, error: `Cargo MSRV must be ${declaredMsrv}, found ${cargoMsrv ?? 'missing'}` };
  }

  const msrvJob = ciWorkflow.match(/\n  msrv:\n([\s\S]*?)(?=\n  [A-Za-z0-9_-]+:\n|$)/)?.[1] ?? '';
  const msrvToolchain = msrvJob.match(/toolchain:\s*([0-9.]+)/)?.[1];
  if (msrvToolchain !== declaredMsrv || !/cargo check --manifest-path src-tauri\/Cargo\.toml --locked(?: --lib)?/.test(msrvJob)) {
    return { ok: false, error: 'CI msrv job must use the declared toolchain and a locked Cargo check' };
  }

  const platformJob = ciWorkflow.match(/\n  platform-compile:\n([\s\S]*?)(?=\n  [A-Za-z0-9_-]+:\n|$)/)?.[1] ?? '';
  if (!/ubuntu-latest/.test(platformJob) || !/macos-latest/.test(platformJob) ||
      !/cargo check --manifest-path src-tauri\/Cargo\.toml --locked(?: --lib)?/.test(platformJob)) {
    return { ok: false, error: 'CI platform-compile job must check Linux and macOS with the lockfile' };
  }

  const releaseToolchain = releaseWorkflow?.match(/toolchain:\s*([0-9.]+)/)?.[1];
  if (releaseToolchain !== declaredMsrv ||
      !/cargo check --manifest-path src-tauri\/Cargo\.toml --locked(?: --lib)?/.test(releaseWorkflow ?? '')) {
    return { ok: false, error: 'release workflow must use the declared MSRV and a locked Cargo check' };
  }

  const documentedMsrv = readme.match(/^- Rust ([0-9]+\.[0-9]+)\+/m)?.[1];
  if (documentedMsrv !== declaredMsrv.slice(0, declaredMsrv.lastIndexOf('.'))) {
    return { ok: false, error: `README must document Rust ${declaredMsrv.slice(0, declaredMsrv.lastIndexOf('.'))}+` };
  }

  // These locked versions are the reason the old 1.77 claim cannot be retained.
  // A lockfile update that changes one of them requires a fresh MSRV audit.
  for (const [name, version] of [['time', '0.3.55'], ['plist', '1.10.0'], ['icu_collections', '2.3.0']]) {
    if (!packageIsLocked(cargoLock, name, version)) {
      return { ok: false, error: `Cargo.lock no longer contains audited ${name} ${version}` };
    }
  }

  return { ok: true, msrv: declaredMsrv };
}
