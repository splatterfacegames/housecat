"""Validate Transit proposal structure and rejection cases; cannot certify semantics/runtime."""
import argparse
from collections import Counter
import copy
import csv
import hashlib
import itertools
import json
from functools import lru_cache
from pathlib import Path

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[4]
SIZES=[1000,100000,100001,1000000,10000000]
ADAPTERS=['desktop','CLI','MCP']
OS=['Windows','macOS','Linux']
FILES=[f'ST-D{i:02}' for i in range(1,8)]+[f'ST-P{i:02}' for i in range(1,6)]
HASHES={'docs/competitive/requirements.csv':'6b2e5cdf58a1eddc4bdf1c2f04924f7b664878f597c777ebb38c81d6bfbb4984','docs/competitive/transit.md':'543418c661434aee76954694055e535841def10dfabba4975fa5388b1bbc7b8a'}
REQUIRED_MAP={
 'cap-1':['O01','O02'], 'cap-2':['R02','R03'], 'cap-3':['R04','R05','R06'], 'cap-4':['R01','R07','R08','R09'],
 'cap-5':['D01','D02','D03','D04','D05','D06','D07','D08'], 'cap-6':['D09','D10'], 'cap-7':['G01','G02','G03','G04'],
 'cap-8':['Q01','Q02','W01','W02'], 'cap-9':['P01','P02','P03','P04','P05','P06'], 'cap-10':['T01','J01','O02'], 'cap-11':['A01','A02','A04'],
 'scenario-1-1':['D01'],'scenario-1-2':['D01','D02','D03','D04','D05','D06','D07'], 'scenario-1-3':['D02','D03','D04','D05','D06','D07','D08'],
 'scenario-2-1':['R01','R02','R03','R05'],'scenario-2-2':['T01'], 'scenario-3-1':['P01','P02'],'scenario-3-2':['P06','P07'],
 'scenario-4-1':['G01'],'scenario-4-2':['G04','Q01'],'scenario-4-3':['W01','P07'],
 'scenario-5-1':['J01'],'scenario-5-2':['J03','M-resources','M-latency','M-recovery'],'scenario-5-3':['J01','J02','M-latency','M-file-correctness'],'scenario-5-4':['O02']}
INHERIT={
 'task-time':['R01','R04','R05','R06','R07','R08','R09','T01','G01','G02','G03','Q02','P06','P07','W01','J01','U01','U02'],
 'file-correctness':[x[3:] for x in FILES]+['T01','J01'], 'interoperability':[x[3:] for x in FILES],
 'resource-fidelity':['R01','R02','R07','R08','T01','T02','G01','G03'],
 'recovery':['J03','P07','O02','O03','A04'],'installation':['O01','O03'],'accessibility':['U01','U02']}
@lru_cache(maxsize=None)
def read(path):
    with path.open(encoding='utf-8-sig',newline='') as f:return list(csv.DictReader(f))
def check(gates,cases,profiles,mapping,lock):
    errors=[]
    def req(ok,why):
        if not ok:errors.append(why)
    for path,digest in HASHES.items():
        req(hashlib.sha256((ROOT/path).read_bytes()).hexdigest()==digest,'immutable source changed: '+path)
    req(lock['files']==HASHES,'source locks changed')
    inventory=read(ROOT/'docs/competitive/requirements.csv')
    src={r['requirement_id']:r for r in inventory if r['requirement_id'].startswith('transit-')}
    req(len(inventory)==lock['inventory_rows']==424,'complete inventory count changed')
    req(sorted(src)==lock['transit_inventory_ids'],'original ID lock drift')
    expected_ids={f'transit-cap-{i}' for i in range(1,12)}|{f'transit-scenario-{s}-{i}' for s,n in [(1,4),(2,3),(3,3),(4,4),(5,5)] for i in range(1,n+1)}
    req(set(src)==expected_ids,'original Transit source IDs changed')
    bg={g['gate_id']:g for g in gates};bc={c['case_id']:c for c in cases};bp={p['applicability_id']:p for p in profiles}
    req(len(bg)==len(gates),'duplicate gates');req(len(bc)==len(cases),'duplicate cases');req(len(bp)==len(profiles),'duplicate profiles')
    expected_gates={f'ST-{d}{i:02}' for d,n in [('R',9),('T',2),('D',10),('P',7),('G',4),('Q',2),('W',2),('J',3),('O',3),('A',5),('U',2),('S',1)] for i in range(1,n+1)}|{'ST-M-'+x for x in ['task-time','file-correctness','interoperability','resource-fidelity','retrieval','latency','resources','terminology','qa','linguistic','recovery','team','privacy','installation','accessibility','cost']}
    req(set(bg)==expected_gates,'required job set missing/changed')
    if not expected_gates<=set(bg):return errors
    expected_profiles={'solo-pro','recipient-freelance','recipient-workstation','professional','professional-plus','lan-resources','host-client','terminal-server','termstar','clm','ai','local-ai','scope'}|{'format-'+f for f in ['DOCX','XLSX','PPTX','DITA','XML','FrameMaker','InDesign','PPF-TPF','SDLPPX-SDLRPX','memoQ-package','XLIFF','Phrase-MXLIFF']}
    req(set(bp)==expected_profiles,'profile scope lost')
    req({c['applicability_id'] for c in cases}==expected_profiles,'unobserved applicability profile')
    for name,rows in [('gates',gates),('cases',cases),('applicability',profiles),('source-map',mapping)]:
        pilotname='cafetran-gates.csv' if name=='gates' else name+'.csv'
        canonical=list(read(ROOT/'tests/acceptance/competitive/ledger-pilot'/pilotname)[0])
        req(lock['schemas'][name]==canonical,'schema lock drift '+name)
        req(all(list(r)==canonical for r in rows),'v2.1 schema mismatch '+name)
    for g in gates:
        gid=g['gate_id']
        req(g['current_result']=='unassessed' and g['dispatch_review']=='pending-L00-L15',gid+' unsupported success/dispatch claim')
        req(g['relevance']=='required',gid+' silent exclusion')
        req(g['fixture_state']=='specified-not-materialized',gid+' invented fixture evidence')
        req(not any(g[x] for x in ['artifact','tested_commit','reviewer']),gid+' unsupported observation')
        req(g['gate_kind'] in ['implementation','metric','scope-resolution'],gid+' bad kind')
        req(g['applicability_id'] in bp,gid+' dangling profile')
        req(g['primary_owner'] in {f'L{i:02}' for i in range(1,15)},gid+' owner invalid')
        req(g['primary_owner'] not in g['support_owners'].split(';'),gid+' duplicate owner')
        for field in ['fixture_setup','action','observable_oracle','match_criterion','exceed_criterion','contract_dependencies','aggregation_rule','external_blocker','rival_edition_entitlement']:
            req(len(g[field].strip())>20,gid+' nonconcrete '+field)
        req(any(c['gate_id']==gid for c in cases),gid+' no observation cases')
        req(any(m['gate_id']==gid for m in mapping),gid+' no provenance')
        if g['gate_kind']=='implementation':req(bool(g['metric_gate_ids']),gid+' missing metric link')
        if g['gate_kind']=='metric':
            req(g['primary_owner']=='L01',gid+' wrong measurement owner')
            req('95%' in g['exceed_criterion'] and any(ch.isdigit() for ch in g['exceed_criterion']),gid+' no quantitative/state criteria')
            req(g['observable_oracle']=='MATCH: '+g['match_criterion']+' EXCEED: '+g['exceed_criterion'],gid+' match/exceed render mismatch')
        for mid in filter(None,g['metric_gate_ids'].split(';')):req(mid in bg and bg[mid]['gate_kind']=='metric',gid+' bad metric reference')
        for dep in filter(lambda d:d!='none',g['gate_dependencies'].split(';')):req(dep in bg,gid+' dangling dependency')
    req(len({g['action'] for g in gates})==len(gates),'duplicated generic actions')
    req(len({g['observable_oracle'] for g in gates})==len(gates),'duplicated generic oracle')
    for gid,owner in {**{f'ST-D{i:02}':'L07' for i in range(1,8)},**{f'ST-P{i:02}':'L06' for i in range(1,6)},'ST-R01':'L09','ST-R02':'L09','ST-R05':'L09','ST-R07':'L09','ST-R08':'L10','ST-R03':'L04','ST-R04':'L04','ST-R06':'L11','ST-R09':'L04','ST-T01':'L04','ST-T02':'L04','ST-Q01':'L03','ST-G01':'L05','ST-G03':'L05','ST-P06':'L10','ST-P07':'L10','ST-W01':'L10','ST-J01':'L10','ST-J02':'L11','ST-J03':'L02','ST-O01':'L14','ST-O02':'L13','ST-D08':'L01','ST-S01':'L01'}.items():req(bg[gid]['primary_owner']==owner,gid+' ownership regression')
    req(bg['ST-D08']['gate_kind']==bg['ST-S01']['gate_kind']=='scope-resolution','unresolved scope disguised as implementation')
    for gid,p in [('R09','clm'),('G01','termstar'),('O02','host-client'),('P06','professional'),('P05','format-Phrase-MXLIFF')]:req(bg['ST-'+gid]['applicability_id']==p,gid+' entitlement conflated')
    for m in mapping:
        req(m['gate_id'] in bg,'dangling source edge')
        req(m['relation'] in ['requirement','metric','fixture','baseline-context','evidence-context'],'invalid source relation')
        req(m['covered_clause'] and m['covered_clause'] in m['source_excerpt'],'nonverbatim covered clause')
        req(hashlib.sha256(m['source_excerpt'].encode()).hexdigest()==m['source_sha256'],'source edge digest drift')
        if m['source_kind']=='immutable-inventory':req(m['source_id'] in src and m['source_excerpt']==src[m['source_id']]['source wording'],'original source text altered')
        else:
            req(m['source_kind'] in ['report-context','plan-context'],'invalid context kind')
            path='docs/competitive/transit.md' if m['source_kind']=='report-context' else 'ATTACK_PLAN.md'
            req(m['source_excerpt'] in (ROOT/path).read_text(encoding='utf-8'),'additional clause absent')
    req({m['source_id'] for m in mapping if m['source_kind']=='immutable-inventory'}==set(src),'original source representation lost')
    for rid,needed in REQUIRED_MAP.items():
        actual={m['gate_id'] for m in mapping if m['source_id']=='transit-'+rid and m['relation'] in ['requirement','metric']}
        req({'ST-'+x for x in needed}<=actual,rid+' substantive jobs hidden/lost')
    for sid,needed in {'transit-report-limits-1':['A05'],'transit-report-limits-2':['A03','A01','A02'],'transit-report-limits-3':['T02'],'transit-report-limits-4':['O01','O02','O03','S01'],'transit-report-editions':['S01','P06','O02','G01','R09']}.items():
        actual={m['gate_id'] for m in mapping if m['source_id']==sid and m['relation']=='requirement'}
        req({'ST-'+x for x in needed}<=actual,sid+' footer/edition job dropped')
    for c in cases:
        req(c['gate_id'] in bg and c['applicability_id'] in bp,c['case_id']+' dangling job/profile')
        req(c['current_result']=='unassessed' and c['fixture_state']=='specified-not-materialized',c['case_id']+' unsupported result')
        req(not any(c[x] for x in ['artifact','tested_commit','reviewer']),c['case_id']+' invented evidence')
        req(bool(c['variation_setup'].strip()),c['case_id']+' missing literal tuple')
        if c['corpus_size']:
            try:
                n=int(c['corpus_size']);req(n in SIZES,c['case_id']+' unregistered size')
                req(c['late_id']==f'C{n-1:06d}' and c['last_id']==f'C{n:06d}' and c['expected_cardinality']==str(n),c['case_id']+' N-bound ID/count drift')
            except ValueError:errors.append(c['case_id']+' malformed size')
        if c['source_case_id']:
            original=bc.get(c['source_case_id']);req(original is not None,c['case_id']+' missing inherited observation')
            if original:
                req(c['source_gate_id']==original['gate_id'],c['case_id']+' wrong inherited gate')
                for k in ['os','applicability_id','corpus_size','late_id','last_id','expected_cardinality','adapter','cache_mode','segment_count','edit_variation','expected_target','replacement_start_utf8','replacement_end_utf8']:req(c[k]==original[k],c['case_id']+' inherited tuple drift '+k)
    def matrix(gid,fields,expected,predicate=lambda c:True):
        actual=Counter(tuple(c[f] for f in fields) for c in cases if c['gate_id']=='ST-'+gid and predicate(c))
        req(actual==Counter(tuple(str(v) for v in row) for row in expected),gid+' required matrix collapsed/replaced')
    matrix('T01',['corpus_size','adapter'],itertools.product(SIZES,ADAPTERS))
    matrix('J01',['corpus_size','segment_count'],itertools.product(SIZES,[1000,10000,100000]))
    matrix('T02',['variation_setup','adapter'],[(r+' / '+a,a) for r,a in itertools.product(['master-restricted','client-restricted','project-allowed'],ADAPTERS+['shared service'])])
    for i in range(1,8):matrix(f'D{i:02}',['edit_variation'],[(e,) for e in ['no-op','single-edit','all-text']])
    for i in range(1,6):
        dialects=['1.2','2.0','2.1','2.2'] if i==4 else ['producer dialect unresolved']
        matrix(f'P{i:02}',['variation_setup','edit_variation'],[(f'dialect={d}; {e}',e) for d,e in itertools.product(dialects,['no-op','single-edit'])])
    matrix('Q01',['variation_setup','adapter'],[(json.dumps(dict(source=s,target=t,rules=r),ensure_ascii=False),a) for s,t,r,a in itertools.product(['Open the valves.','Open the stopcocks.','The valveless pump.'],['弁を開く。','栓を開く。','開く。'],['enabled','disabled'],ADAPTERS)])
    matrix('W02',['variation_setup','adapter'],[(f'actor={a}; QA={q}',r) for a,q,r in itertools.product(['T','X','R'],['defect','clean'],ADAPTERS)])
    matrix('O02',['applicability_id','variation_setup'],itertools.product(['lan-resources','host-client','terminal-server'],['denied write','stale write','disconnect retry','service restart']))
    matrix('O03',['os','variation_setup'],itertools.product(OS,['clean-install','upgrade','interrupted-upgrade','backup-restore']))
    vectors=[dict(vector='RTL-Latin-selection',initial='فتح valve 42',caret_utf8=12,start_utf8=7,end_utf8=12,selected='valve',after_delete='فتح  42',after_undo='فتح valve 42'),dict(vector='combining-grapheme',initial='Ae\u0301B',caret_utf8=4,start_utf8=1,end_utf8=4,selected='e\u0301',after_delete='AB',after_undo='Ae\u0301B'),dict(vector='ZWJ-grapheme',initial='A👩‍🔧B',caret_utf8=12,start_utf8=1,end_utf8=12,selected='👩‍🔧',after_delete='AB',after_undo='A👩‍🔧B')]
    matrix('U01',['os','variation_setup'],itertools.product(OS,['Japanese IME; popup open','Japanese IME; popup closed']+[json.dumps(v,ensure_ascii=False,sort_keys=True) for v in vectors]))
    for c in cases:
        if c['gate_id']=='ST-U01' and c['variation_setup'].startswith('{'):
            v=json.loads(c['variation_setup'])
            req(c['expected_target']==v['after_undo'] and c['replacement_start_utf8']==str(v['start_utf8']) and c['replacement_end_utf8']==str(v['end_utf8']),c['case_id']+' native range/oracle mismatch')
    matrix('U02',['os','variation_setup'],[(o,f'{s} / {t} / {l} / {m}') for o,s,t,l,m in itertools.product(OS,['100%','150%','200%'],['light','dark','high-contrast'],['small1024x768','dual1920x1080'],['keyboard','native-screen-reader'])])
    for name,ops in [('retrieval',['exact-context','fuzzy','fragment']),('latency',['exact-context','fuzzy','filter','edit','cancel'])]:matrix('M-'+name,['corpus_size','cache_mode','measurement'],itertools.product(SIZES,['cold','warm'],ops))
    matrix('M-resources',['corpus_size','segment_count','cache_mode','variation_setup'],[(n,s,cache,json.dumps(dict(files=100,languages=['ja','de','fr'],concepts=k),sort_keys=True)) for n,s,cache,k in itertools.product(SIZES,[1000,10000,100000],['cold','warm'],[10000,100000])],lambda c:c['measurement']=='memory-disk-import-startup')
    matrix('M-resources',['variation_setup','cache_mode','segment_count','expected_cardinality'],[(json.dumps(dict(bytes=10000000,units=100000,concepts=0,TM=0),sort_keys=True),cache,100000,100000) for cache in ['cold','warm']],lambda c:c['measurement']=='xml-import-10000000-bytes')
    req(all(c['measurement'] in ['memory-disk-import-startup','xml-import-10000000-bytes'] for c in cases if c['gate_id']=='ST-M-resources'),'undeclared resource cohort')
    matrix('M-cost',['cost_stratum','applicability_id'],[('desktop-only','solo-pro'),('LAN-TM','host-client'),('local-MT','local-ai'),('consented-cloud-MT','ai')])
    for name in ['terminology','qa']:
        matrix('M-'+name,['variation_setup','measurement'],[(f'language={l}; concepts={n}',m) for l,m,n in itertools.product(['en-ja','en-de','de-ja'],['quality','operator-correction-time'],[10000,100000] if name=='terminology' else [0])])
    matrix('M-team',['applicability_id','variation_setup'],[(p,f'actors={n}; schedule={s}; 100 files; ja,de,fr') for p,n,s in itertools.product(['lan-resources','host-client','terminal-server'],[2,5,25],['denied','stale','disconnect-retry'])])
    for name,deps in INHERIT.items():
        expect=Counter(c['case_id'] for c in cases if c['gate_id'] in {'ST-'+d for d in deps})
        if name=='recovery':expect=Counter({cid:n*12 for cid,n in expect.items()})
        actual=Counter(c['source_case_id'] for c in cases if c['gate_id']=='ST-M-'+name)
        req(actual==expect,name+' measured source-case matrix incomplete')
    faults=['crash','disk-full','disconnect','delayed-result'];boundaries=['before-durable-commit','after-commit-before-ack','after-ack']
    original_recovery={c['case_id'] for c in cases if c['gate_id'] in {'ST-J03','ST-P07','ST-O02','ST-O03','ST-A04'}}
    actual=[]
    for c in cases:
        if c['gate_id']!='ST-M-recovery':continue
        try:v=json.loads(c['variation_setup'])
        except ValueError:errors.append('recovery tuple not explicit JSON');continue
        required={'workflow','source_case_id','source_variation','fault','boundary','expected_state','inject','release','release_seconds','timeout_seconds','next_edit'}
        req(set(v)==required,c['case_id']+' recovery protocol fields lost')
        if not required<=set(v):continue
        actual.append((c['source_case_id'],v['fault'],v['boundary']))
        req(v['source_case_id']==c['source_case_id'] and v['workflow']==c['source_gate_id'],c['case_id']+' wrong recovery workflow')
        req(v['release_seconds']==10 and v['timeout_seconds']==120,c['case_id']+' fault duration/deadline drift')
        req('RECOVERY-NEXT' in v['next_edit'] and 'restart/readback' in v['next_edit'],c['case_id']+' missing next-edit endpoint')
        for field in ['inject','release','expected_state']:req(len(v[field])>70,c['case_id']+' nonconcrete '+field)
        if v['fault']=='disk-full':req('ENOSPC' in v['inject'] and 'filler' in v['release'],c['case_id']+' missing disk fault/release')
        if v['fault']=='crash':req('terminate' in v['inject'] and 'launch' in v['release'],c['case_id']+' missing crash/restart')
        if v['fault']=='disconnect':req('transport' in v['inject'] and 'restore' in v['release'],c['case_id']+' missing disconnect/restore')
        if v['fault']=='delayed-result':req('hold' in v['inject'] and 'release' in v['release'],c['case_id']+' missing held response/release')
    req(Counter(actual)==Counter(itertools.product(original_recovery,faults,boundaries)),'recovery workflow x fault x boundary matrix collapsed')
    for gid in ['ST-R03','ST-R04','ST-R05','ST-R06','ST-R07','ST-R08','ST-R09']:
        req({'ST-R01','ST-R02'}<=set(bg[gid]['gate_dependencies'].split(';')),gid+' corrected attached preparation dependencies missing')
        for token in ['Preparation before the observed action','wrong P1↔E1ja absent','reset to this snapshot']:req(token in bg[gid]['fixture_setup'],gid+' missing prepared reference state')
    for gid in ['ST-M-task-time','ST-M-recovery']:
        for token in ['all36 completion durations','35th value','paired operator blocks','both36-value p95s','right-censored','operator-median estimator']:req(token in bg[gid]['action'],gid+' missing p95 protocol '+token)
    for gid in ['ST-M-terminology','ST-M-qa']:
        for token in ['paired gold sentence/unit resampling','positive/negative and defect-category','TP/FP/FN','upper95% FP-rate ratioCI','durable acknowledgement','persisted target and accepted state','residual-error and introduced-error','At300 seconds','Both ordinary and ceiling']:req(token in bg[gid]['action'],gid+' quality/correction controls lost '+token)
        for field in ['match_criterion','exceed_criterion']:req('residual' in bg[gid][field] and 'introduced-error' in bg[gid][field],gid+' missing error guardrail '+field)
    for gid in ['ST-M-terminology','ST-M-resources']:
        for token in ['i=3..K','G plus six-digit','K unique concept IDs','3*K language nodes','9*K-6 term strings','exactly1 image','canonical ordered UTF8 JSON']:req(token in bg[gid]['fixture_setup'],gid+' missing cardinality recipe '+token)
    for token in ['decimal10000000 bytes','i=1..100000','pad=10000000-len(head+body+tail)-7','pad=6899976','100000 p elements','creates0 units']:req(token in bg['ST-M-resources']['fixture_setup'],'exact XML recipe lost '+token)
    for token in ['source_case_id x fault x boundary','Run1000 paired','t0=t_release','Stop t1 only','RECOVERY-NEXT','within120s after release','Missing hook']:req(token in bg['ST-M-recovery']['action'],'recovery endpoint/failure rule lost '+token)
    for token in ['Shift+Left five times','Left moves from end_utf8 to start_utf8','Press Delete once','Undo once','save/restart']:req(token in bg['ST-U01']['action'],'native vector procedure lost '+token)
    req(all(c['expected_target']=='前蓋を開く後' and c['replacement_start_utf8']==c['replacement_end_utf8']=='3' for c in cases if c['gate_id']=='ST-R06'),'concordance insertion oracle drift')
    for gid,tokens in {
      'ST-D01':['footnote','image','Word'], 'ST-R02':['folder','server container'], 'ST-P03':['memoQ','return'],
      'ST-G01':['three-language','image','approval owner'], 'ST-R09':['CLM','missing context'],
      'ST-J01':['100','3*S','300','per language'], 'ST-T01':['100001','context/origin/voice','cannot pass preservation'],
      'ST-M-resources':['1GB','3s','5s','20%'], 'ST-M-latency':['50ms','100ms','250ms','1000ms','500ms'],
      'ST-M-recovery':['1000','25%'], 'ST-M-installation':['100-hour','20%'],
      'ST-M-terminology':['100 independent','Two linguists','10k/100k','25%','20%'],
      'ST-M-qa':['200 independent','balanced defect/clean','Two reviewers','Japanese','RTL','combining','25%','20%'],
      'ST-M-cost':['100000','10 projects','2 users','API tokens','kWh','36 months','+/-20%','25%']}.items():
        text=' '.join(bg[gid][k] for k in ['fixture_setup','action','observable_oracle'])
        for token in tokens:req(token in text,gid+' lost required control '+token)
    req('20%' not in bg['ST-M-interoperability']['match_criterion'],'handoff match wrongly requires superiority')
    for metric,control in [('terminology','terminology'),('qa','qa'),('cost','cost')]:req(lock['metric_protocol_controls'][control] in bg['ST-M-'+metric]['action'],'locked metric workload removed')
    # Typed state graph, exact case evidence and hard-coded cross-metric obligations.
    graph={};edges={}
    for g in gates:
        gid=g['gate_id']
        try:es=json.loads(g['prerequisites_json'])
        except (ValueError,TypeError):es=[];errors.append(gid+' malformed prerequisites')
        if not isinstance(es,list):errors.append(gid+' prerequisites not array');es=[]
        edges[gid]=[]
        for e in es:
            if not isinstance(e,dict) or set(e)!={'for_state','branch','gate_id','required_state','case_ids'}:errors.append(gid+' invalid typed fields');continue
            if e['for_state'] not in ['matched','exceeded'] or e['required_state'] not in ['matched','exceeded'] or e['branch'] not in ['always','ceiling']:errors.append(gid+' invalid typed state');continue
            req(e['branch']=='always' or e['for_state']=='exceeded',gid+' conditional matched edge')
            req(e['gate_id'] in bg,gid+' missing prerequisite gate')
            if not isinstance(e['case_ids'],list) or not e['case_ids'] or not all(isinstance(c,str) for c in e['case_ids']):errors.append(gid+' empty/nonlist evidence');continue
            req(len(set(e['case_ids']))==len(e['case_ids']),gid+' duplicate evidence IDs')
            req(all(c in bc and bc[c]['gate_id']==e['gate_id'] for c in e['case_ids']),gid+' unrelated prerequisite evidence')
            edges[gid].append(e);graph.setdefault((gid,e['for_state']),set()).add((e['gate_id'],e['required_state']))
    def has(gid,target,state='matched',required='matched',branch='always',selected=None):
        target=target if target.startswith('ST-') else 'ST-'+target
        selected=selected or [c['case_id'] for c in cases if c['gate_id']==target]
        return any(e['gate_id']==target and e['for_state']==state and e['required_state']==required and e['branch']==branch and set(e['case_ids'])==set(selected) for e in edges[gid])
    for g in gates:
        for dep in g['gate_dependencies'].split(';'):
            if dep!='none':req(has(g['gate_id'],dep),g['gate_id']+' untyped/incomplete prerequisite')
        if g['gate_kind']=='metric':req(has(g['gate_id'],g['gate_id'],state='exceeded'),g['gate_id']+' exceed bypasses own match')
    for gid,target,state,required in [('ST-M-interoperability','M-file-correctness','matched','matched'),('ST-M-file-correctness','M-interoperability','exceeded','exceeded'),('ST-M-resources','M-retrieval','matched','matched'),('ST-M-resources','M-latency','matched','matched'),('ST-M-privacy','M-installation','exceeded','matched')]:req(has(gid,target,state,required),gid+' lost/weak cross-metric state')
    for gid,deps,branch in [('ST-M-resource-fidelity',['R01','R07','R08','T01','G01','G03'],'always'),('ST-M-retrieval',['R05','R09'],'ceiling')]:
        selected=[c['case_id'] for c in cases if c['gate_id']=='ST-M-task-time' and c['source_gate_id'] in {'ST-'+d for d in deps}]
        req(has(gid,'M-task-time','exceeded','exceeded',branch,selected),gid+' incorrect exact timing subset')
    visited=set()
    def visit(node,active):
        if node in active:errors.append('typed-state cycle');return
        if node in visited:return
        for dep in graph.get(node,[]):visit(dep,active|{node})
        visited.add(node)
    for node in graph:visit(node,set())
    return errors

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--self-test',action='store_true');args=parser.parse_args()
    data=[read(HERE/'gates.csv'),read(HERE/'cases.csv'),read(HERE/'applicability.csv'),read(HERE/'source-map.csv'),json.loads((HERE/'source-lock.json').read_text(encoding='utf-8'))]
    errors=check(*data)
    if errors:raise SystemExit('\n'.join(errors))
    mutations=[]
    if args.self_test:
        def reject(label,mutate):
            changed=copy.deepcopy(data);mutate(changed)
            if not check(*changed):raise SystemExit('Accepted invalid mutation: '+label)
            mutations.append(label)
        reject('source excerpt altered',lambda x:x[3][0].update(source_excerpt='Altered'))
        reject('source lock tampered',lambda x:x[4]['files'].update({'docs/competitive/transit.md':'0'*64}))
        reject('invented matched observation',lambda x:x[0][0].update(current_result='matched'))
        reject('invented acquired fixture',lambda x:x[1][0].update(fixture_state='materialized'))
        reject('native DOCX assigned package owner',lambda x:next(g for g in x[0] if g['gate_id']=='ST-D01').update(primary_owner='L06'))
        reject('CLM entitlement collapsed',lambda x:next(g for g in x[0] if g['gate_id']=='ST-R09').update(applicability_id='solo-pro'))
        reject('scope silently excluded',lambda x:next(g for g in x[0] if g['gate_id']=='ST-D08').update(relevance='excluded'))
        reject('reference navigation hidden as context',lambda x:[m.update(relation='evidence-context') for m in x[3] if m['source_id']=='transit-cap-3' and m['gate_id']=='ST-R05'])
        reject('export-policy footer dropped',lambda x:x[3].__setitem__(slice(None),[m for m in x[3] if m['source_id']!='transit-report-limits-3']))
        selected={'ST-T01','ST-P01','ST-P02','ST-P03','ST-P04','ST-P05','ST-D01','ST-D02','ST-D03','ST-G03','ST-U01','ST-O02'}
        for c in data[1]:
            if c['gate_id'] in selected:
                cid=c['case_id'];reject('missing cell '+cid,lambda x,cid=cid:x[1].__setitem__(slice(None),[c for c in x[1] if c['case_id']!=cid]))
        for gid in ['ST-Q01','ST-W02','ST-T02','ST-U02','ST-M-team','ST-J01']:
            selected_cases=[c for c in data[1] if c['gate_id']==gid]
            for c in selected_cases:
                cid=c['case_id'];other=selected_cases[(selected_cases.index(c)+1)%len(selected_cases)]
                replacement={k:other[k] for k in ['variation_setup','adapter','os','applicability_id','corpus_size','segment_count']}
                reject('replaced tuple '+cid,lambda x,cid=cid,replacement=replacement:next(c for c in x[1] if c['case_id']==cid).update(replacement))
        reject('lost original100001 size',lambda x:x[1].__setitem__(slice(None),[c for c in x[1] if c['corpus_size']!='100001']))
        reject('wrong late ID',lambda x:next(c for c in x[1] if c['gate_id']=='ST-T01' and c['corpus_size']=='1000').update(late_id='C100000'))
        reject('missing desktop cost',lambda x:x[1].__setitem__(slice(None),[c for c in x[1] if c['cost_stratum']!='desktop-only']))
        reject('lost QA gold controls',lambda x:next(g for g in x[0] if g['gate_id']=='ST-M-qa').update(action='Time200 QA units.'))
        reject('lost terminology adjudication',lambda x:next(g for g in x[0] if g['gate_id']=='ST-M-terminology').update(action='Measure100 terms.'))
        reject('lost cost workload',lambda x:next(g for g in x[0] if g['gate_id']=='ST-M-cost').update(action='Compare license prices.'))
        def change_edge(x,gid,target,operation):
            g=next(g for g in x[0] if g['gate_id']==gid);es=json.loads(g['prerequisites_json']);e=next(e for e in es if e['gate_id']==target);operation(es,e);g['prerequisites_json']=json.dumps(es)
        for label,op in [('missing edge',lambda es,e:es.remove(e)),('untyped edge',lambda es,e:e.pop('required_state')),('weakened exceed',lambda es,e:e.update(required_state='matched')),('invalid state',lambda es,e:e.update(required_state='partial'))]:reject(label,lambda x,op=op:change_edge(x,'ST-M-file-correctness','ST-M-interoperability',op))
        reject('real state cycle',lambda x:change_edge(x,'ST-M-interoperability','ST-M-file-correctness',lambda es,e:e.update(required_state='exceeded')))
        reject('unrelated resource timing',lambda x:change_edge(x,'ST-M-resource-fidelity','ST-M-task-time',lambda es,e:e.update(case_ids=[next(c['case_id'] for c in x[1] if c['gate_id']=='ST-M-task-time' and c['source_gate_id']=='ST-U01')])))
        reject('missing native all-text metric observation',lambda x:x[1].__setitem__(slice(None),[c for c in x[1] if not(c['gate_id']=='ST-M-file-correctness' and c['source_gate_id']=='ST-D01' and c['edit_variation']=='all-text')]))
        seen=set()
        for c in data[1]:
            if c['gate_id']!='ST-M-recovery':continue
            v=json.loads(c['variation_setup']);key=(v['workflow'],v['fault'],v['boundary'])
            if key in seen:continue
            seen.add(key);cid=c['case_id']
            reject('missing recovery workflow/fault/boundary '+cid,lambda x,cid=cid:x[1].__setitem__(slice(None),[c for c in x[1] if c['case_id']!=cid]))
        def modify_recovery(x,**kw):
            c=next(c for c in x[1] if c['gate_id']=='ST-M-recovery');v=json.loads(c['variation_setup']);v.update(kw);c['variation_setup']=json.dumps(v,ensure_ascii=False,sort_keys=True)
        reject('missing fault injection',lambda x:modify_recovery(x,inject='Run fault.'))
        reject('missing fault release',lambda x:modify_recovery(x,release='Continue.'))
        reject('missing recovery next edit',lambda x:modify_recovery(x,next_edit='Window is visible'))
        reject('changed recovery timeout',lambda x:modify_recovery(x,timeout_seconds=0))
        for gid,field,token in [
            ('ST-M-task-time','action','all36 completion durations'),('ST-M-recovery','action','both36-value p95s'),
            ('ST-M-recovery','action','Stop t1 only'),('ST-M-recovery','action','within120s after release'),
            ('ST-M-terminology','action','paired gold sentence/unit resampling'),('ST-M-qa','action','positive/negative and defect-category'),
            ('ST-M-terminology','action','residual-error and introduced-error'),('ST-M-qa','action','Both ordinary and ceiling'),
            ('ST-M-qa','action','persisted target and accepted state'),('ST-M-terminology','action','At300 seconds'),
            ('ST-M-terminology','fixture_setup','9*K-6 term strings'),('ST-M-resources','fixture_setup','pad=6899976'),
            ('ST-U01','action','Shift+Left five times'),('ST-U01','action','Left moves from end_utf8 to start_utf8')]:
            reject('lost correction protocol '+gid+' '+token,lambda x,gid=gid,field=field,token=token:next(g for g in x[0] if g['gate_id']==gid).__setitem__(field,next(g for g in x[0] if g['gate_id']==gid)[field].replace(token,'REMOVED')))
        for gid in ['ST-R04','ST-R07','ST-R08','ST-R09']:
            reject('missing reference preparation '+gid,lambda x,gid=gid:next(g for g in x[0] if g['gate_id']==gid).update(gate_dependencies='none'))
        reject('wrong concept-size resource tuple',lambda x:next(c for c in x[1] if c['gate_id']=='ST-M-resources' and c['measurement']=='memory-disk-import-startup').update(variation_setup=json.dumps(dict(files=100,languages=['ja','de','fr'],concepts=2),sort_keys=True)))
        reject('missing exact XML cohort',lambda x:x[1].__setitem__(slice(None),[c for c in x[1] if not(c['gate_id']=='ST-M-resources' and c['measurement']=='xml-import-10000000-bytes' and c['cache_mode']=='cold')]))
        reject('wrong XML cardinality',lambda x:next(c for c in x[1] if c['gate_id']=='ST-M-resources' and c['measurement']=='xml-import-10000000-bytes').update(expected_cardinality='99999'))
    g,c,p,m,_=data
    print(json.dumps(dict(validation='PASS: structural proposal only; semantic/runtime acceptance not certified',original_inventory_rows=424,original_transit_source_ids=len({r['source_id'] for r in m if r['source_kind']=='immutable-inventory'}),gates_by_kind=dict(Counter(r['gate_kind'] for r in g)),declared_cases=len(c),profiles=len(p),source_edges=len(m),typed_prerequisite_edges=sum(len(json.loads(r['prerequisites_json'])) for r in g),successful_observations=0,dispatch_review='pending-L00-L15',unresolved_scope=[r['gate_id'] for r in g if r['gate_kind']=='scope-resolution'],rejected_mutation_count=len(mutations)),indent=2))

if __name__=='__main__':main()
