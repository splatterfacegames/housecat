"""Validate OmegaT ledger structure and declared regressions, never competitive success."""
from __future__ import annotations
import argparse
import copy
import csv
import hashlib
import itertools
import json
import re
from collections import Counter
from pathlib import Path

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[4]
SIZES=['1000','100000','100005','1000000','10000000']
ROUTES=['desktop','CLI','MCP']
OS=['Windows','macOS','Linux']
SOURCE_HASHES={'docs/competitive/requirements.csv':'6b2e5cdf58a1eddc4bdf1c2f04924f7b664878f597c777ebb38c81d6bfbb4984','docs/competitive/omegat.md':'9d61881a6cd4159d64f0b210774a169e9765ec7798f738a4e9bc07d477c97c2a'}
FIELDS=[
 'gate_id,gate_kind,user_job,relevance,fixture_id,fixture_setup,fixture_state,action,observable_oracle,required_variations,primary_owner,support_owners,contract_dependencies,gate_dependencies,rival,product,rival_version,rival_edition_entitlement,rival_deployment,applicability_id,housecat_deployment,source_date,baseline_evidence,metric_gate_ids,current_result,external_blocker,artifact,tested_commit,reviewer,dispatch_review,match_criterion,exceed_criterion,aggregation_rule,prerequisites_json',
 'source_id,source_kind,source_location,source_sha256,source_excerpt,covered_clause,relation,gate_id,coverage_note',
 'case_id,gate_id,variation_setup,os,applicability_id,fixture_state,current_result,artifact,tested_commit,reviewer,source_gate_id,source_case_id,corpus_size,late_id,last_id,expected_cardinality,adapter,cache_mode,segment_count,measurement,cost_stratum,edit_variation,expected_target,replacement_start_utf8,replacement_end_utf8',
 'applicability_id,product,version,deployment,entitlement_and_unknowns,source_section']
def read(name):
    with (HERE/name).open(encoding='utf-8',newline='') as f:return list(csv.DictReader(f))
def check(gates,mapping,cases,profiles,lock):
    errors=[]
    def require(ok,message):
        if not ok:errors.append(message)
    def product(*xs):return Counter(itertools.product(*xs))
    for rows,fields in zip([gates,mapping,cases,profiles],FIELDS):
        require(bool(rows) and all(list(row)==fields.split(',') for row in rows),'accepted v2.1 column schema changed')
    require(lock['files']==SOURCE_HASHES,'pinned30bca26 source hashes changed')
    for path,sha in lock['files'].items():require(hashlib.sha256((ROOT/path).read_bytes()).hexdigest()==sha,'immutable source changed: '+path)
    require(set(lock['files'])=={'docs/competitive/requirements.csv','docs/competitive/omegat.md'},'source file lock scope')
    with (ROOT/'docs/competitive/requirements.csv').open(encoding='utf-8-sig',newline='') as f:inventory=list(csv.DictReader(f))
    require(len(inventory)==lock['inventory_rows']==424,'inventory row count changed')
    source={r['requirement_id']:r for r in inventory if r['requirement_id'].startswith('omegat-')}
    require(sorted(source)==lock['omegat_inventory_ids'],'original OmegaT IDs changed')
    byid={g['gate_id']:g for g in gates}; bycase={c['case_id']:c for c in cases}; pids={p['applicability_id'] for p in profiles}
    require(len(byid)==len(gates),'duplicate gate ID');require(len(bycase)==len(cases),'duplicate case ID');require(len(pids)==len(profiles),'duplicate profile')
    require(all(g.startswith('OT-') for g in byid),'invalid gate namespace')
    for g in gates:
        gid=g['gate_id']
        require(g['gate_kind'] in {'implementation','metric','scope-resolution'},gid+' kind')
        require(g['relevance']=='required' and g['current_result']=='unassessed' and g['dispatch_review']=='pending-L00-L15',gid+' unauthorized state/exclusion')
        require(g['fixture_state']=='specified-not-materialized',gid+' invented fixture')
        require(not any(g[k] for k in ['artifact','tested_commit','reviewer']),gid+' unsupported evidence')
        require(g['applicability_id'] in pids,gid+' unknown applicability')
        for key in ['fixture_setup','action','observable_oracle','match_criterion','exceed_criterion','aggregation_rule','required_variations','external_blocker','contract_dependencies','rival_edition_entitlement']:
            require(len(g[key].strip())>=12,gid+' nonconcrete '+key)
        require(g['primary_owner'] in {f'L{i:02}' for i in range(1,15)},gid+' bad owner')
        require(g['primary_owner'] not in g['support_owners'].split(';'),gid+' primary duplicated')
        require(all(s in {f'L{i:02}' for i in range(1,16)} for s in g['support_owners'].split(';') if s),gid+' bad support')
        if g['gate_kind']=='metric':
            require(g['primary_owner']=='L01',gid+' metric owner')
            require(g['action'].startswith(lock.get('original_metric_actions',{}).get(gid,'MISSING ORIGINAL ACTION')),gid+' original workload/control prefix removed')
            require('95%' in g['exceed_criterion'] and bool(re.search(r'\d',g['match_criterion'])),gid+' missing quantitative/statistical predicate')
            require(g['observable_oracle']=='MATCH: '+g['match_criterion']+' EXCEED: '+g['exceed_criterion'],gid+' ambiguous predicates')
            require(g['action']==lock['metric_actions'].get(gid),gid+' lost preregistered workload/adjudication controls')
        elif g['gate_kind']=='implementation':require(bool(g['metric_gate_ids']),gid+' no metric')
        for mid in filter(None,g['metric_gate_ids'].split(';')):require(mid in byid and byid[mid]['gate_kind']=='metric',gid+' invalid metric')
        require(any(c['gate_id']==gid for c in cases),gid+' no case')
        require(any(m['gate_id']==gid for m in mapping),gid+' no source')
    require(len({g['action'] for g in gates})==len(gates),'generic duplicate actions')
    require(len({g['observable_oracle'] for g in gates})==len(gates),'generic duplicate oracles')
    source_texts={name:(ROOT/name).read_text(encoding='utf-8') for name in ['docs/competitive/omegat.md','ATTACK_PLAN.md']}
    for m in mapping:
        require(m['gate_id'] in byid,'dangling source edge')
        require(m['relation'] in {'requirement','fixture','baseline-context','evidence-context','metric'},'bad source relation')
        require(bool(m['covered_clause']) and m['covered_clause'] in m['source_excerpt'],'nonverbatim covered clause')
        require(hashlib.sha256(m['source_excerpt'].encode()).hexdigest()==m['source_sha256'],'source edge hash drift')
        if m['source_kind']=='immutable-inventory':
            require(m['source_id'] in source and source[m['source_id']]['source wording']==m['source_excerpt'],'original source text altered')
        elif m['source_kind'] in {'report-context','plan'}:
            path='docs/competitive/omegat.md' if m['source_kind']=='report-context' else 'ATTACK_PLAN.md'
            require(m['source_excerpt'] in source_texts[path],'context absent from frozen source')
        else:require(False,'bad source kind')
    require({m['source_id'] for m in mapping if m['source_kind']=='immutable-inventory'}==set(source),'original source coverage incomplete')
    # Whole parent strings preserve Dr. split by the historical fragment inventory.
    for i in range(1,6):
        sid=f'omegat-scenario-{i}-full-context'
        expected=next(r['parent wording'] for r in source.values() if r['parent scenario']==f'omegat-scenario-{i}')
        require(any(m['source_id']==sid and m['source_excerpt']==expected and m['relation']=='fixture' for m in mapping),sid+' missing full scenario')
    critical={
      'omegat-cap-2':{'T01','T02','T03','T05','T06','T09'},'omegat-cap-4':{'G01','G02','G03','G04','G05'},
      'omegat-cap-8':{'D01','D02','D03','D04','D05','D06'},'omegat-cap-9':{'H01','H02','H03','H04','H05'},
      'omegat-scenario-2-4':{'G01','G03'},'omegat-scenario-2-6':{'T07','O02'},
      'omegat-scenario-3-7':{'S01','S02','S03','S04'},'omegat-scenario-4-2':{'Q02','Q03','Q04','Q05'},
      'omegat-scenario-5-2':{'R01','R02','R03'},'omegat-report-qualified-2':{'A01','A02','A03'},'omegat-report-qualified-3':{'O01','O02','O04','H01','H02','H03'}}
    for sid,targets in critical.items():
        actual={m['gate_id'][3:] for m in mapping if m['source_id']==sid and m['relation']=='requirement'}
        require(targets<=actual,sid+' hidden or dropped job')
    owner={**{f'OT-D{i:02}':'L07' for i in range(1,6)},**{f'OT-Q{i:02}':'L03' for i in range(1,6)},**{f'OT-R{i:02}':'L11' for i in range(1,5)},'OT-S04':'L02','OT-T02':'L09','OT-T05':'L04','OT-G03':'L05','OT-H01':'L13','OT-H02':'L13','OT-O02':'L14','OT-A02':'L12'}
    for gid,expected in owner.items():require(byid.get(gid,{}).get('primary_owner')==expected,gid+' owner regression')
    for gid in ['OT-D06','OT-T09']:require(byid.get(gid,{}).get('gate_kind')=='scope-resolution',gid+' unknown scope disappeared')
    for p in profiles:
        require('6.1.1' in p['version'] and '6.1.0' in p['version'],'version mismatch erased')
        require(bool(p['entitlement_and_unknowns']),p['applicability_id']+' missing specific unknowns')
    require({'team-Git','team-SVN','local-MT','cloud-MT','formats-unresolved','resource-CSV','resource-TBX2'}<=pids,'profile scope collapsed')
    for c in cases:
        require(c['gate_id'] in byid and c['applicability_id'] in pids,'dangling case/profile')
        require(c['current_result']=='unassessed' and c['fixture_state']=='specified-not-materialized','case invented outcome')
        require(not any(c[k] for k in ['artifact','tested_commit','reviewer']),'case unsupported evidence')
        if c['corpus_size']:
            try:
                n=int(c['corpus_size']);require(c['corpus_size'] in SIZES and c['expected_cardinality']==str(n) and c['late_id']==f'U{n-1:08}' and c['last_id']==f'U{n:08}',c['case_id']+' N-binding')
            except ValueError:require(False,'invalid N')
        if c['source_case_id']:
            original=bycase.get(c['source_case_id'])
            require(original is not None and original['gate_id']==c['source_gate_id'],'invalid source case')
            if original:
                for key in ['os','applicability_id','corpus_size','late_id','last_id','expected_cardinality','adapter','edit_variation']:
                    expanded_os=key=='os' and c['gate_id'] in ['OT-M-recovery','OT-M-privacy'] and original['os']=='protocol-machine; exact OS/build pending' and c['os'] in OS
                    require(c[key]==original[key] or expanded_os,c['case_id']+' source dimension drift '+key)
    def cohort(gid):return [c for c in cases if c['gate_id']=='OT-'+gid]
    require(lock['execution_contract']['career_sizes']==[int(n) for n in SIZES],'career sizes changed')
    for gid in ['T03','T05','T06']:
        require(Counter((c['corpus_size'],c['adapter']) for c in cohort(gid))==product(SIZES,ROUTES),gid+' size/route matrix')
    for gid,producer in [('D01','Word'),('D02','Excel'),('D03','PowerPoint'),('D04','LibreOffice Writer'),('D05','browser')]:
        expected=Counter((f'filter={mode}; edit={edit}; producer={producer}; exact build/options pending',route,edit) for mode,edit,route in itertools.product(['default','include-optional'],['no-op','single-edit','translate-all'],ROUTES))
        require(Counter((c['variation_setup'],c['adapter'],c['edit_variation']) for c in cohort(gid))==expected,gid+' format/filter/edit/route matrix')
    for gid in ['G01','G02','G03']:require(Counter(c['variation_setup'] for c in cohort(gid))==Counter(ROUTES),gid+' glossary routes')
    for gid in ['S01','S02','S03','S04','S05']:
        require(Counter(c['variation_setup'] for c in cohort(gid))==Counter(' / '.join(x) for x in itertools.product(['plain-text','DOCX'],ROUTES)),gid+' format/route matrix')
    for gid in ['Q01','Q02','Q03','Q04','Q05']:
        require(Counter((c['os'],c['variation_setup']) for c in cohort(gid))==Counter((o,l+' / '+p) for o,l,p in itertools.product(OS,['en-US','fr-FR'],['clean-profile','existing-profile'])),gid+' spelling OS/locale/profile matrix')
    for gid in ['R01','R03']:
        require(Counter((c['os'],c['variation_setup']) for c in cohort(gid))==product(OS,['en→ar','en→he']),gid+' RTL matrix')
    require(Counter((c['os'],c['variation_setup']) for c in cohort('R02'))==Counter((o,l+' / '+op) for o,l,op in itertools.product(OS,['en→ar','en→he'],['navigate','select-replace','delete-undo','insert-tag','copy-paste','undo','export-reimport'])),'R02 OS/language/operation matrix')
    require(Counter((c['os'],c['variation_setup']) for c in cohort('R04'))==product(OS,['popup-open','popup-closed']),'R04 native IME matrix')
    require(Counter(c['variation_setup'] for c in cohort('T07'))==Counter(' / '.join(x) for x in itertools.product(['master-restricted','client-restricted','project-allowed'],ROUTES+['shared service'],['absent','existing SENTINEL'])),'T07 authority/resource/route/output matrix')
    for gid in ['H01','H02','H03']:
        resources=['project_save.tmx','writable glossary'] if gid in ['H03','H04','H05'] else ['project_save.tmx' if gid=='H01' else 'writable glossary']
        variants=['keep-A','keep-B'] if gid=='H03' else ['online','disconnect-retry']
        require(Counter((c['applicability_id'],c['variation_setup']) for c in cohort(gid))==Counter(('team-'+v,f'{v} / {r} / {t}') for v,r,t in itertools.product(['Git','SVN'],resources,variants)),gid+' Git/SVN/resource/workflow matrix')
    require(Counter((c['applicability_id'],c['variation_setup'],c['adapter']) for c in cohort('H04'))==Counter(('team-'+v,f'{v} / {r} / {conn} / {branch}','native-client') for v,r,conn,branch in itertools.product(['Git','SVN'],['project_save.tmx','writable glossary'],['online','disconnect-retry'],['nonoverlap','overlap-keep-current','overlap-accept-inverse'])),'H04 exact history/rollback matrix')
    authority=[]
    for v,r,conn,actor,op,route in itertools.product(['Git','SVN'],['project_save.tmx','writable glossary'],['online','disconnect-retry'],['A','B','C'],['read','write','export'],['native-client','direct-service']):
        for dest in (['absent','existing SENTINEL'] if op=='export' else ['none']):authority.append(('team-'+v,f'{v} / {r} / {conn} / actor={actor} / operation={op} / destination={dest}',route))
    authority.extend(('team-'+v,f'{v} / {r} / {conn} / grant-then-stale-write',route) for v,r,conn,route in itertools.product(['Git','SVN'],['project_save.tmx','writable glossary'],['online','disconnect-retry'],['native-client','direct-service']))
    require(Counter((c['applicability_id'],c['variation_setup'],c['adapter']) for c in cohort('H05'))==Counter(authority),'H05 actor/read-write-export/route/output/grant matrix')
    require(Counter((c['variation_setup'],c['adapter'],c['expected_target']) for c in cohort('T02'))==Counter((f'direction={d}; query={q}; hit={hit}; empty-draft insertion',r,t) for d,q,hit,t in [('source','Open valve','A','Ouvrir la vanne'),('target','Fermer la vanne','B','Fermer la vanne')] for r in ROUTES),'T02 query-hit-insert target mismatch')
    require(Counter((c['os'],c['variation_setup']) for c in cohort('O01'))==product(OS,['clean-install','upgrade','interrupted-upgrade','uninstall-preserve-data','rollback']),'O01 OS/install path matrix')
    require(Counter((c['os'],c['variation_setup']) for c in cohort('O02'))==Counter((dst,f'backup-origin={src}; restore-destination={dst}; network blocked') for src,dst in itertools.product(OS,OS)),'O02 cross-platform restore matrix')
    for gid in ['M-retrieval','M-latency']:
        require(Counter((c['corpus_size'],c['cache_mode'],c['variation_setup']) for c in cohort(gid) if c['corpus_size'])==product(SIZES,['cold','warm'],['query-family='+f for f in ['exact-context','fuzzy','concordance']]),gid+' query/size/cache matrix')
    require(Counter((c['corpus_size'],c['segment_count']) for c in cohort('M-resources'))==product(SIZES,['1000','10000','100000']),'M-resources size/segment matrix')
    for name in ['M-task-time','M-file-correctness','M-resource-fidelity','M-interoperability','M-automation','M-installation','M-onboarding']:
        deps=byid.get('OT-'+name,{}).get('gate_dependencies','').split(';')
        expected=Counter(c['case_id'] for c in cases if c['gate_id'] in deps)
        require(Counter(c['source_case_id'] for c in cohort(name))==expected,name+' missing inherited observation')
    for name,locales in [('M-terminology',['en','fr','ja']),('M-qa',['en','fr','ja','ar','he','combining'])]:
        require(Counter((c['variation_setup'],c['measurement']) for c in cohort(name))==product(['locale='+l for l in locales],['quality','operator-correction-time']),name+' gold/correction-time strata')
    require(Counter((c['os'],c['variation_setup']) for c in cohort('M-accessibility'))==Counter((o,f'locale={l}; scale={s}; theme={t}; mode={m}; viewport=1024x768') for o,l,s,t,m in itertools.product(OS,['ar','he','ja','en','fr'],['100','150','200'],['light','dark'],['keyboard-only','screen-reader'])),'M-accessibility full matrix')
    require(Counter((c['cost_stratum'],c['applicability_id']) for c in cohort('M-cost'))==Counter([('desktop-only','desktop'),('LAN-team','team-Git'),('local-MT','local-MT'),('consented-cloud-MT','cloud-MT')]),'M-cost deployment strata')
    require(Counter((c['applicability_id'],c['variation_setup']) for c in cohort('M-team'))==Counter(('team-'+v,f'{v} / users={u} / {r}') for v,u,r in itertools.product(['Git','SVN'],['2','5','25'],['project_save.tmx','writable glossary'])),'M-team protocol/user/resource matrix')
    require(Counter((c['applicability_id'],c['variation_setup']) for c in cohort('M-linguistic'))==product(['desktop','local-MT','cloud-MT'],['language='+p+'; heldout120' for p in ['en/fr','ja/en']]),'M-linguistic provider/language matrix')
    recovery_boundaries={'S04':['before durable commit','after commit before receipt','after receipt'],'R02':['before durable commit','after commit before receipt','after receipt'],'T05':['before temp flush','after temp flush before atomic replace','after replace before receipt'],'H03':['before merge commit','after commit before client acknowledgment','after acknowledgment'],'O02':['before backup manifest commit','before destination replacement','after replacement before receipt'],'O01':['before migration commit','after commit before receipt','after receipt'],'A02':['before accepted-target commit','after accepted-target commit before receipt','after acceptance receipt'],'A03':[]}
    outcomes={'cancel':('cancellation','cancelled'),'HTTP503':('failure','failed-HTTP503'),'malformed':('payload-rejection','rejected-malformed'),'stale-human-B':('stale-rejection','rejected-stale-revision1')}
    def boundaries_for(src):
        if src['gate_id']=='OT-A03':
            kind=outcomes.get(src['variation_setup'].split(' / ')[0],('INVALID',))[0]
            return [f'before {kind}-state commit',f'after {kind}-state commit before receipt',f'after {kind} receipt']
        return recovery_boundaries[src['gate_id'][3:]]
    def reachable(src,f,b):return f!='disk-full' or b.startswith('before ') or (src['gate_id']=='OT-T05' and b=='after temp flush before atomic replace')
    expected_recovery=Counter((src['case_id'],o,f,b) for src in cases if src['gate_id'][3:] in recovery_boundaries and (src['gate_id']!='OT-O01' or src['variation_setup']=='interrupted-upgrade') for o in OS if src['os'] not in OS or src['os']==o for f in ['crash','disk-full','disconnect','stale-response'] for b in boundaries_for(src) if reachable(src,f,b))
    expected_privacy=Counter((src['case_id'],o) for src in cases if src['gate_id'] in ['OT-O04','OT-O02','OT-T07','OT-A02','OT-A03'] for o in OS if src['os'] not in OS or src['os']==o)
    actual_recovery=Counter();actual_privacy=Counter()
    for name in ['M-recovery','M-privacy']:
        for c in cohort(name):
            src=bycase.get(c['source_case_id'])
            require(src is not None,name+' missing exact source fixture')
            try:d=json.loads(c['variation_setup'])
            except (ValueError,TypeError):require(False,name+' malformed bound tuple');continue
            require(isinstance(d,dict),name+' nonobject bound tuple')
            if not isinstance(d,dict):continue
            require(all(d.get(k) for k in ['workflow','source_variation','route','resource','provider']),name+' incomplete concrete binding')
            if src:
                require(d.get('source_variation')==src['variation_setup'] and d.get('workflow')==src['gate_id'][3:],name+' wrong source operation')
                expected_route=src['adapter'] or next((r for r in ROUTES+['shared service'] if r in src['variation_setup']),'native-client')
                require(d.get('route')==expected_route,name+' route mismatch')
                if src['gate_id'] in ['OT-A02','OT-A03']:
                    require(d.get('provider') in ['Ollama-loopback','Ollama-controlled-LAN','DeepL-selected-cloud','OpenAI-selected-cloud'] and d['provider'] in src['variation_setup'],name+' missing exact provider')
            if name=='M-recovery':
                require(all(d.get(k) for k in ['family','operation','fault','fault_target','boundary','expected_state','detection_event','repair','stop']),name+' missing fault event/oracle')
                if src and src['gate_id']=='OT-A03':
                    state=outcomes.get(src['variation_setup'].split(' / ')[0],('INVALID','INVALID'))[1]
                    require(d.get('expected_state')==f'human-B at revision2 unchanged; q1 terminal state={state}; zero q1 target commits; replay outcome receipt only',name+' wrong terminal MT state')
                    require('never issue provider retry or accept q1 target' in d.get('repair',''),name+' revives terminal MT request')
                if d.get('fault')=='disk-full':require('still-pending' in d.get('fault_target',''),name+' no pending write for ENOSPC')
                delivered=d.get('boundary','').startswith('after ') and 'before' not in d.get('boundary','')
                mt=src is not None and src['gate_id'] in ['OT-A02','OT-A03']
                if delivered and (d.get('fault')=='stale-response' or mt and d.get('fault')=='disconnect'):
                    require(all(d.get(k) for k in ['replay_request_id','replay_original_operation','replay_t0','replay_action','replay_oracle']),name+' missing after-ack read-only replay')
                    require(d.get('replay_request_id')==f'receipt-replay/{c["source_case_id"]}/{c["os"]}/{d.get("fault")}/{d.get("boundary")}/trial-{{ordinal}}',name+' replay request identity reused or unbound')
                    require(d.get('replay_t0')=='controller monotonic dispatch of NEW read-only receipt lookup after original acknowledgment',name+' replay clock uses old acknowledgment')
                    require('never mutation resubmission, provider retry or target acceptance' in d.get('replay_action',''),name+' replay has mutation side effect')
                    require('zero new target/resource/revision changes, zero provider sends' in d.get('replay_oracle',''),name+' replay oracle permits effects')
                    if d.get('fault')=='stale-response':
                        require(d.get('detection_event')=='NEW replay request timeout at replay-t0+5 seconds',name+' timeout has no new pending replay')
                        require('NEW read-only replay reply at replay-t0+10 seconds' in d.get('repair','') and 'pending NEW read-only receipt-replay reply' in d.get('fault_target',''),name+' holds already delivered receipt')
                if mt and d.get('fault')=='disconnect':
                    require('Actual native-client to authoritative local engine/service command-and-receipt bridge' in d.get('transport','') and 'not the selected MT provider connection' in d.get('transport',''),name+' disconnect targets unused provider transport')
                    require(bool(d.get('pending_local_operation')) and ('NEW read-only receipt lookup/replay' in d['pending_local_operation'] if delivered else 'issued local acceptance/terminal-state command pending commit/result delivery' in d['pending_local_operation']),name+' no pending local delivery operation')
                    require('traced local command/receipt bridge while named local operation is pending' in d.get('detection_event','') and 'restore the same local command/receipt bridge exactly5 seconds' in d.get('repair',''),name+' local disconnect clock/repair missing')
                actual_recovery[(c['source_case_id'],c['os'],d.get('fault'),d.get('boundary'))]+=1
            else:
                require(all(d.get(k) for k in ['job','egress_oracle','capture_start','capture_stop','timing_start','timing_stop']),name+' missing capture/timing endpoint')
                if src and src['gate_id']=='OT-A03':require(d.get('egress_oracle')=='one explicitly consented initial q1 send; zero NEW sends after terminal q1 outcome; no q2 in this case',name+' initial versus post-cancel sends conflated')
                actual_privacy[(c['source_case_id'],c['os'])]+=1
    require(actual_recovery==expected_recovery,'M-recovery exact workflow/OS/fault/boundary matrix')
    require(actual_privacy==expected_privacy,'M-privacy exact source-workflow/OS matrix')
    review_tokens={
      'H04':{'fixture_setup':['commits r2','commits r3','at r4'],'action':['overlap-keep-current drops only the durable keep-current decision/cancellation receipt','Keep-current executes zero inverse commits'],'observable_oracle':['K2 always retains r3','keep-current retains r4','accept-inverse restores r1','replay adds no second inverse','creates zero inverse commits before or after retry']},
      'H05':{'fixture_setup':['A has read/write/export','B read only','C nonmember has none'],'action':['O grants B write','expected r1'],'observable_oracle':['C read/write/export denied','existing SENTINEL hash unchanged','stale r1 write still conflicts','except separate rejected-attempt audit']},
      'M-team':{'action':['t0 is sender receipt of durable acknowledgment','t1 is first native render','no averaging recipients before quantile','visibility p95<=500ms']},
      'A03':{'action':['Explicitly consent to q1','without a new provider send or target acceptance','separately authorized fresh operation q2'],'observable_oracle':['human-B at revision2 unchanged','zero new sends after cancellation or terminal rejection']},
      'M-recovery':{'action':['Original1000 cycles per OS retained:250 each','additionally30 reset cycles per explicit tuple','RECOVERY-PROBE target before→after','Fault definitions:','it never retroactively fails a committed write'],'exceed_criterion':['unsuccessful rival recovery leaves comparative speed unresolved']},
      'M-privacy':{'action':['Start capture before launching','each of3 fresh process-attributed captures','PRIVACY-PROBE before→after','Provider-only capture is not evidence','Pre-send denial or withheld consent permits zero data sends','exactly one explicitly consented initial q1 send and zero NEW sends']}}
    for name in ['M-task-time','M-recovery']:
        review_tokens.setdefault(name,{})['aggregation_rule']=['all36 durations','never the12 operator medians','ceil(0.95*n)','Resample12 paired operator clusters10000','Preserve the original median analysis unchanged']
    for name in ['M-retrieval','M-latency']:
        review_tokens.setdefault(name,{})['fixture_setup']=['replace only U00000010..U00000049, do not append TUs','U(i) and U(i+20) both source','competing ID must remain retrievable','cardinality exactlyN']
    review_tokens['M-latency']['action']=['(100*b+j) modulo m','item appears75 times','item100 times','latency uses paired blocks only']
    for name,fields in review_tokens.items():
        for field,tokens in fields.items():
            for token in tokens:require(token in byid.get('OT-'+name,{}).get(field,''),name+' missing review control '+token)
    require('cannot pass declared preservation until resolved' in byid.get('OT-T05',{}).get('observable_oracle',''),'T05 warning is not preservation guard')
    require('P2=[' in byid.get('OT-S01',{}).get('fixture_setup',''),'S01 full initial/decimal/quote oracle lost')
    require('does not establish SRX interchange' in byid.get('OT-S05',{}).get('fixture_setup',''),'OmegaT SRX caveat erased')
    require('20%' not in byid.get('OT-M-interoperability',{}).get('match_criterion',''),'match incorrectly requires superiority')

    # Typed states avoid a false cycle from file-matched → handoff-matched →
    # handoff-exceeded → file-exceeded. Every dependency is evidence-case bound.
    graph={}; edges_by={}
    for g in gates:
        gid=g['gate_id']
        try:edges=json.loads(g['prerequisites_json'])
        except (ValueError,TypeError):require(False,gid+' malformed typed prerequisites');edges=[]
        if not isinstance(edges,list):require(False,gid+' prerequisites not list');edges=[]
        valid=[]
        for e in edges:
            if not isinstance(e,dict) or set(e)!={'for_state','branch','gate_id','required_state','case_ids'}:
                require(False,gid+' invalid typed edge fields');continue
            if e['for_state'] not in ['matched','exceeded'] or e['required_state'] not in ['matched','exceeded'] or e['branch'] not in ['always','ceiling']:
                require(False,gid+' invalid typed states');continue
            require(e['gate_id'] in byid,gid+' missing prerequisite')
            require(e['branch']=='always' or e['for_state']=='exceeded',gid+' ceiling gates match')
            ids=e['case_ids']
            if not isinstance(ids,list) or not ids or not all(isinstance(x,str) for x in ids):require(False,gid+' invalid prerequisite case list');continue
            require(len(set(ids))==len(ids),gid+' repeated prerequisite case')
            require(all(x in bycase and bycase[x]['gate_id']==e['gate_id'] for x in ids),gid+' wrong evidence cases')
            graph.setdefault((gid,e['for_state']),set()).add((e['gate_id'],e['required_state']))
            valid.append(e)
        edges_by[gid]=valid
        if g['gate_kind']=='metric':require(valid==lock['required_metric_edges'].get(gid),gid+' weakened or omitted locked typed prerequisite')
        for dep in g['gate_dependencies'].split(';'):
            if dep!='none':require(any(e['gate_id']==dep and e['for_state']=='matched' and e['required_state']=='matched' and e['branch']=='always' and set(e['case_ids'])=={c['case_id'] for c in cases if c['gate_id']==dep} for e in valid),gid+' implementation prerequisite incomplete')
        if g['gate_kind']=='metric':require(any(e['gate_id']==gid and e['for_state']=='exceeded' and e['required_state']=='matched' and set(e['case_ids'])=={c['case_id'] for c in cases if c['gate_id']==gid} for e in valid),gid+' exceed bypasses own matched state')
    def typed(consumer,target,state='matched',transition='matched',branch='always',subset=None):
        require(any(e['gate_id']=='OT-'+target and e['required_state']==state and e['for_state']==transition and e['branch']==branch and (subset is None or set(e['case_ids'])==set(subset)) for e in edges_by.get('OT-'+consumer,[])),consumer+' required state/subset edge '+target)
    typed('M-interoperability','M-file-correctness')
    typed('M-file-correctness','M-interoperability','exceeded','exceeded')
    typed('M-resource-fidelity','M-task-time','exceeded','exceeded',subset=[c['case_id'] for c in cohort('M-task-time') if c['source_gate_id'] in {'OT-T05','OT-T06','OT-G01','OT-G02','OT-G03','OT-G04'}])
    typed('M-retrieval','M-task-time','exceeded','exceeded','ceiling',subset=[c['case_id'] for c in cohort('M-task-time') if c['source_gate_id'] in {'OT-T03','OT-T08'}])
    typed('M-resources','M-retrieval');typed('M-resources','M-latency');typed('M-latency','M-retrieval');typed('M-privacy','M-installation',transition='exceeded')
    done=set()
    def visit(node,active):
        if node in active:require(False,'typed prerequisite cycle');return
        if node in done:return
        for dep in graph.get(node,set()):visit(dep,active|{node})
        done.add(node)
    for node in graph:visit(node,set())
    return errors

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--self-test',action='store_true');args=parser.parse_args()
    inputs=[read('gates.csv'),read('source-map.csv'),read('cases.csv'),read('applicability.csv'),json.loads((HERE/'source-lock.json').read_text(encoding='utf-8'))]
    errors=check(*inputs)
    if errors:raise SystemExit('\n'.join(errors))
    rejected=[]
    def reject(label,mutation):
        altered=copy.deepcopy(inputs);mutation(altered)
        if not check(*altered):raise SystemExit('ACCEPTED BAD MUTATION: '+label)
        rejected.append(label)
    def g(x,gid):return next(g for g in x[0] if g['gate_id']=='OT-'+gid)
    if args.self_test:
        reject('inventory hash drift',lambda x:x[4]['files'].__setitem__('docs/competitive/requirements.csv','0'*64))
        reject('source text corruption',lambda x:x[1][0].update(source_excerpt='altered'))
        reject('missing original broken Dr. fragment',lambda x:x[1].__setitem__(slice(None),[m for m in x[1] if m['source_id']!='omegat-scenario-3-2']))
        reject('missing full segmentation sentence',lambda x:x[1].__setitem__(slice(None),[m for m in x[1] if m['source_id']!='omegat-scenario-3-full-context']))
        reject('hidden Git SVN implementation',lambda x:[m.update(relation='evidence-context') for m in x[1] if m['source_id']=='omegat-cap-9'])
        reject('wrong native format owner',lambda x:g(x,'D01').update(primary_owner='L06'))
        reject('scope removed',lambda x:g(x,'D06').update(gate_kind='implementation'))
        reject('success claim',lambda x:g(x,'T05').update(current_result='matched'))
        reject('invented fixture acquisition',lambda x:x[2][0].update(fixture_state='materialized'))
        reject('N=100005 replaced with1m IDs',lambda x:next(c for c in x[2] if c['gate_id']=='OT-T05' and c['corpus_size']=='100005').update(late_id='U00999999'))
        reject('lost warning guard',lambda x:g(x,'T05').update(observable_oracle='Metadata warnings count as preserved.'))
        reject('lost decimal initials quote oracle',lambda x:g(x,'S01').update(fixture_setup='Dr. Smith arrived. He left.'))
        reject('lost offline gold adjudication',lambda x:g(x,'M-qa').update(action='Time a spellcheck.'))
        reject('lost cost workload',lambda x:g(x,'M-cost').update(action='Compare license prices.'))
        reject('lost original version mismatch',lambda x:x[3][0].update(version='6.1.1'))
        # Drop every required cell in high-risk original report matrices; expected
        # products are derived above from the frozen job, never from case counts.
        targets={'T03','T05','T06','D01','D02','D03','D04','D05','Q01','Q02','Q03','Q04','Q05','R01','R02','R03','R04','H01','H02','H03','H04','H05','O02','M-cost'}
        for c in inputs[2]:
            if c['gate_id'][3:] in targets:
                cid=c['case_id'];reject('missing '+cid,lambda x,cid=cid:x[2].__setitem__(slice(None),[c for c in x[2] if c['case_id']!=cid]))
        for c in [c for c in inputs[2] if c['gate_id']=='OT-T07']:
            cid=c['case_id'];other='project-allowed / desktop / absent' if c['variation_setup']!='project-allowed / desktop / absent' else 'master-restricted / desktop / absent'
            reject('replaced permission tuple '+cid,lambda x,cid=cid,other=other:next(c for c in x[2] if c['case_id']==cid).update(variation_setup=other))
        def change(x,consumer,target,operation):
            row=g(x,consumer);edges=json.loads(row['prerequisites_json']);e=next(e for e in edges if e['gate_id']=='OT-'+target);operation(edges,e);row['prerequisites_json']=json.dumps(edges)
        reject('untyped state',lambda x:change(x,'M-file-correctness','M-interoperability',lambda es,e:e.pop('required_state')))
        reject('weakened exceeded prerequisite',lambda x:change(x,'M-file-correctness','M-interoperability',lambda es,e:e.update(required_state='matched')))
        reject('missing typed edge',lambda x:change(x,'M-file-correctness','M-interoperability',lambda es,e:es.remove(e)))
        reject('real state cycle',lambda x:change(x,'M-interoperability','M-file-correctness',lambda es,e:e.update(required_state='exceeded')))
        reject('wrong timing evidence subset',lambda x:change(x,'M-resource-fidelity','M-task-time',lambda es,e:e.update(case_ids=[next(c['case_id'] for c in x[2] if c['gate_id']=='OT-M-task-time' and c['source_gate_id']=='OT-R04')])))
        reject('gain in match',lambda x:g(x,'M-interoperability').update(match_criterion='Need20% faster.'))
        def binding_change(x,name,field,value):
            row=next(c for c in x[2] if c['gate_id']=='OT-'+name)
            data=json.loads(row['variation_setup']);data[field]=value;row['variation_setup']=json.dumps(data)
        for name in ['M-recovery','M-privacy']:
            reject('missing concrete source '+name,lambda x,name=name:next(c for c in x[2] if c['gate_id']=='OT-'+name).update(source_case_id=''))
            reject('wrong bound route '+name,lambda x,name=name:binding_change(x,name,'route','invented-route'))
            reject('missing event endpoint '+name,lambda x,name=name:binding_change(x,name,'stop' if name=='M-recovery' else 'capture_stop',''))
        reject('wrong recovery boundary',lambda x:binding_change(x,'M-recovery','boundary','invented boundary'))
        reject('missing recovery fault',lambda x:binding_change(x,'M-recovery','fault',''))
        def lose_provider(x):
            row=next(c for c in x[2] if c['gate_id']=='OT-M-privacy' and c['source_gate_id']=='OT-A02');d=json.loads(row['variation_setup']);d['provider']='none';row['variation_setup']=json.dumps(d)
        reject('provider-free MT privacy claim',lose_provider)
        reject('target concordance inserts wrong A target',lambda x:next(c for c in x[2] if c['gate_id']=='OT-T02' and 'hit=B' in c['variation_setup']).update(expected_target='Ouvrir la vanne'))
        for name,field,token in [('H04','fixture_setup','commits r3'),('H04','observable_oracle','K2 always retains r3'),('H04','observable_oracle','keep-current retains r4'),('H05','observable_oracle','C read/write/export denied'),('H05','observable_oracle','stale r1 write still conflicts'),('H05','observable_oracle','existing SENTINEL hash unchanged'),('M-task-time','aggregation_rule','all36 durations'),('M-recovery','aggregation_rule','never the12 operator medians'),('M-team','action','t0 is sender receipt of durable acknowledgment'),('M-team','action','no averaging recipients before quantile'),('M-latency','action','(100*b+j) modulo m'),('M-retrieval','fixture_setup','replace only U00000010..U00000049, do not append TUs')]:
            def remove_review_control(x,name=name,field=field,token=token):
                row=g(x,name);row[field]=row[field].replace(token,'REMOVED')
                if field=='action':x[4]['metric_actions'][row['gate_id']]=row[field]
            reject('removed review control '+name+' '+token,remove_review_control)
        reject('latency bypasses retrieval quality',lambda x:change(x,'M-latency','M-retrieval',lambda es,e:es.remove(e)))
        def mt_tuple_change(x,name,field,value):
            row=next(c for c in x[2] if c['gate_id']=='OT-'+name and c['source_gate_id']=='OT-A03' and 'cancel' in c['variation_setup'])
            data=json.loads(row['variation_setup']);data[field]=value;row['variation_setup']=json.dumps(data)
        reject('post-send cancellation claims zero initial sends',lambda x:mt_tuple_change(x,'M-privacy','egress_oracle','zero ALL sends'))
        reject('cancelled q1 reaches accepted-target commit',lambda x:mt_tuple_change(x,'M-recovery','boundary','before accepted-target commit'))
        reject('terminal q1 overwrites human-B',lambda x:mt_tuple_change(x,'M-recovery','expected_state','B=Fermer la vanne. accepted from q1'))
        reject('terminal q1 automatically retried',lambda x:mt_tuple_change(x,'M-recovery','repair','resend q1 until accepted'))
        def postcommit_diskfull(x):
            row=next(c for c in x[2] if c['gate_id']=='OT-M-recovery' and json.loads(c['variation_setup'])['fault']=='disk-full')
            data=json.loads(row['variation_setup']);data['boundary']='after receipt';row['variation_setup']=json.dumps(data)
        reject('ENOSPC retroactively fails committed write',postcommit_diskfull)
        reject('keep-current drops nonexistent inverse receipt',lambda x:g(x,'H04').update(action=g(x,'H04')['action'].replace('overlap-keep-current drops only the durable keep-current decision/cancellation receipt','overlap-keep-current drops inverse commit receipt')))
        reject('keep-current creates inverse commit',lambda x:g(x,'H04').update(observable_oracle=g(x,'H04')['observable_oracle'].replace('creates zero inverse commits before or after retry','creates one inverse commit')))
        def replay_change(x,field,value,disconnect=False):
            row=next(c for c in x[2] if c['gate_id']=='OT-M-recovery' and c['source_gate_id']=='OT-A03' and (d:=json.loads(c['variation_setup']))['fault']==('disconnect' if disconnect else 'stale-response') and d['boundary'].startswith('after ') and 'before' not in d['boundary'])
            data=json.loads(row['variation_setup']);data[field]=value;row['variation_setup']=json.dumps(data)
        reject('after-ack timeout missing new replay',lambda x:replay_change(x,'replay_request_id',''))
        reject('after-ack replay reuses original operation ID',lambda x:replay_change(x,'replay_request_id','q1'))
        reject('after-ack replay clock starts at original acknowledgment',lambda x:replay_change(x,'replay_t0','original acknowledgment time'))
        reject('after-ack replay holds delivered receipt',lambda x:replay_change(x,'fault_target','already delivered q1 receipt'))
        reject('after-ack replay changes target',lambda x:replay_change(x,'replay_oracle','new target commit permitted'))
        reject('MT disconnect targets completed provider request',lambda x:replay_change(x,'transport','selected MT provider connection',True))
        reject('MT disconnect has no pending local operation',lambda x:replay_change(x,'pending_local_operation','none',True))
        reject('MT disconnect restores unrelated endpoint',lambda x:replay_change(x,'repair','reconnect provider endpoint',True))
    print(json.dumps(dict(validation='PASS structural proposal only; independent semantic review and runtime evidence pending',original_inventory_rows=424,original_omegat_ids=38,gates_by_kind=dict(Counter(g['gate_kind'] for g in inputs[0])),declared_cases=len(inputs[2]),profiles=len(inputs[3]),source_map_edges=len(inputs[1]),typed_prerequisite_edges=sum(len(json.loads(g['prerequisites_json'])) for g in inputs[0]),successful_observations=0,rejected_mutation_count=len(rejected),rejected_mutation_families=['source immutability/provenance','original38 IDs and full5 scenarios','concrete format/resource/spelling/RTL/Git/SVN/restore matrices','permission tuple replacement','metric gold/cost controls','typed states/subsets/cycles']),indent=2))
if __name__=='__main__':main()
