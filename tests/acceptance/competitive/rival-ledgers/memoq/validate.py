"""Validate memoQ ledger structure and rejection invariants, never certify outcomes."""
import argparse
import copy
import csv
import hashlib
import itertools
import json
from collections import Counter
from pathlib import Path

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[4]
SIZES=['1000','100000','100001','1000000','10000000']
ROUTES=['desktop','CLI','MCP']
HASHES={'docs/competitive/requirements.csv':'6b2e5cdf58a1eddc4bdf1c2f04924f7b664878f597c777ebb38c81d6bfbb4984','docs/competitive/memoq.md':'c8f08898ba3caa9d8071d5b5e4fe277e6af4292c8f8af7b94dbb0f06254a6ba5'}
SCHEMAS={
'gates':'gate_id gate_kind user_job relevance fixture_id fixture_setup fixture_state action observable_oracle required_variations primary_owner support_owners contract_dependencies gate_dependencies rival product rival_version rival_edition_entitlement rival_deployment applicability_id housecat_deployment source_date baseline_evidence metric_gate_ids current_result external_blocker artifact tested_commit reviewer dispatch_review match_criterion exceed_criterion aggregation_rule prerequisites_json'.split(),
'cases':'case_id gate_id variation_setup os applicability_id fixture_state current_result artifact tested_commit reviewer source_gate_id source_case_id corpus_size late_id last_id expected_cardinality adapter cache_mode segment_count measurement cost_stratum edit_variation expected_target replacement_start_utf8 replacement_end_utf8'.split(),
'source-map':'source_id source_kind source_location source_sha256 source_excerpt covered_clause relation gate_id coverage_note'.split(),
'applicability':'applicability_id product version deployment entitlement_and_unknowns source_section'.split()}
EXPECTED_GATES=('E01 E02 E03 E04 E05 T01 T02 T03 T04 G01 G02 G03 Q01 Q02 Q03 Q04 Q05 Q06 Q07 D01 D02 D03 D04 D05 P01 P02 P03 P04 P05 P06 R01 R02 R03 R04 R05 N01 N02 C01 C02 C03 O01 O02 O03 S01 S02 '+ ' '.join('M-'+x for x in ['task-time','file-correctness','interoperability','resource-fidelity','retrieval','latency','resources','terminology','qa','review','linguistic','mt','recovery','team','updates','automation','accessibility','privacy','installation','cost'])).split()
OWNERS={**{x:'L11' for x in ['E02','E03','E04','E05']},'E01':'L02',**{x:'L04' for x in ['T01','T02','T03','T04']},'G01':'L05','G02':'L05','G03':'L13',**{x:'L03' for x in ['Q01','Q02','Q03','Q06','Q07']},'Q04':'L10','Q05':'L10','D01':'L07','D02':'L07','D03':'L08','D04':'L07','D05':'L08',**{f'P{i:02}':'L06' for i in range(1,7)},**{f'R{i:02}':'L10' for i in range(1,6)},'N01':'L12','N02':'L12',**{f'C{i:02}':'L13' for i in range(1,4)},**{f'O{i:02}':'L14' for i in range(1,4)},'S01':'L01','S02':'L01'}

def read(name):
    with (HERE/(name+'.csv')).open(encoding='utf-8',newline='') as f:
        reader=csv.DictReader(f)
        if reader.fieldnames!=SCHEMAS[name]:raise ValueError('schema differs from accepted v2.1: '+name)
        return list(reader)

def check(gs,cs,ms,ps,lock):
    errors=[]
    def req(ok,message):
        if not ok:errors.append(message)
    req(lock.get('files')==HASHES,'source lock differs from pinned Git source hashes')
    for p,h in HASHES.items():req(hashlib.sha256((ROOT/p).read_bytes()).hexdigest()==h,'immutable source changed: '+p)
    with (ROOT/'docs/competitive/requirements.csv').open(encoding='utf-8-sig',newline='') as f:inv=list(csv.DictReader(f))
    src={r['requirement_id']:r for r in inv if r['requirement_id'].startswith('memoq-')}
    req(len(inv)==lock.get('inventory_rows')==424,'inventory row count changed')
    req(sorted(src)==lock.get('memoq_inventory_ids'),'selected original ID set changed')
    report=(ROOT/'docs/competitive/memoq.md').read_text(encoding='utf-8')
    plan=(ROOT/'ATTACK_PLAN.md').read_text(encoding='utf-8')
    gd={g['gate_id']:g for g in gs};cd={c['case_id']:c for c in cs};pd={p['applicability_id']:p for p in ps}
    req(len(gd)==len(gs) and len(cd)==len(cs) and len(pd)==len(ps),'duplicate identity')
    req(set(gd)=={'MQ-'+x for x in EXPECTED_GATES},'memoQ job scope removed/changed')
    req(set(pd)=={'tpro-local','tpro-assigned','tpro-review','pm','tms','connector','local-mt','cloud-mt'}|{'format-'+f for f in ['XLSX','CSV','DOCX','MQXLIFF','bilingual-RTF','bilingual-Word','XLIFF','package']},'edition/format scope changed')
    req(lock.get('execution_contract',{}).get('tm_sizes')==list(map(int,SIZES)),'exact 100001/scale scope changed')
    prior=lock.get('pre_correction_metric_actions',{})
    req(hashlib.sha256(json.dumps(prior,ensure_ascii=False,sort_keys=True,separators=(',',':')).encode()).hexdigest()=='a6ac2afb638f7225451db31533ee11635e0abb6016de0ab5a180638dab33ada4','original metric controls changed during correction')
    for g in gs:
        gid=g['gate_id'];kind=g['gate_kind']
        req(g['current_result']=='unassessed' and g['dispatch_review']=='pending-L00-L15','unsupported success/dispatch: '+gid)
        req(g['relevance']=='required' and g['fixture_state']=='specified-not-materialized','excluded/invented fixture: '+gid)
        req(not any(g[x] for x in ['artifact','tested_commit','reviewer']),'invented evidence: '+gid)
        req(kind in ['implementation','metric','scope-resolution'],'invalid gate kind: '+gid)
        req(g['applicability_id'] in pd,'missing profile: '+gid)
        for field in ['fixture_setup','action','observable_oracle','match_criterion','exceed_criterion','contract_dependencies','external_blocker','rival_edition_entitlement','aggregation_rule']:
            req(len(g[field].strip())>=20,'nonconcrete/missing '+field+': '+gid)
        req(g['primary_owner']==('L01' if kind=='metric' else OWNERS.get(gid[3:])),'wrong job owner: '+gid)
        req(g['primary_owner'] not in g['support_owners'].split(';'),'owner duplicated: '+gid)
        req(any(c['gate_id']==gid for c in cs),'gate without cases: '+gid)
        req(any(m['gate_id']==gid for m in ms),'gate without source: '+gid)
        if kind=='implementation':req(bool(g['metric_gate_ids']),'missing metric linkage: '+gid)
        for mid in filter(None,g['metric_gate_ids'].split(';')):req(mid in gd and gd[mid]['gate_kind']=='metric','invalid metric linkage: '+gid)
        if kind=='metric':
            req(g['action']==lock.get('metric_actions',{}).get(gid),'registered metric procedure drift: '+gid)
            req(bool(prior.get(gid)) and g['action'].startswith(prior.get(gid,'')),'correction removed prior metric action: '+gid)
            req('95%' in g['observable_oracle'] and any(x.isdigit() for x in g['match_criterion']+g['exceed_criterion']),'metric lacks numerical/statistical rule: '+gid)
            for token in ['same recorded','Twelve qualified operators','30 reset repetitions','counterbalanced','10000','80% power','no pooling','Freeze input/gold hashes']:
                req(token in g['action'],'lost measurement control '+token+': '+gid)
    req(len({g['action'] for g in gs})==len(gs),'generic duplicated action')
    req(len({g['observable_oracle'] for g in gs})==len(gs),'generic duplicated oracle')
    for m in ms:
        req(m['gate_id'] in gd,'dangling source edge')
        req(m['relation'] in ['requirement','fixture','baseline-context','evidence-context','metric'],'invalid source relation')
        req(bool(m['covered_clause']) and m['covered_clause'] in m['source_excerpt'],'nonverbatim covered clause')
        req(hashlib.sha256(m['source_excerpt'].encode()).hexdigest()==m['source_sha256'],'source excerpt hash drift')
        if m['source_kind']=='immutable-inventory':req(m['source_id'] in src and m['source_excerpt']==src.get(m['source_id'],{}).get('source wording'),'original wording changed')
        elif m['source_kind']=='report-context':req(m['source_excerpt'] in report and m['source_id'].startswith('memoq-report-'),'report context drift')
        elif m['source_kind']=='plan-context':req(m['source_excerpt'] in plan,'plan source drift')
        else:req(False,'unknown source kind')
    req({m['source_id'] for m in ms if m['source_kind']=='immutable-inventory'}==set(src),'lost original ID coverage')
    # Capability contexts cannot replace material behaviors, especially edition-specific jobs.
    obligations={'memoq-cap-1':['E01','E02','E03','E04','E05','R01'],'memoq-cap-2':['T01'],'memoq-cap-3':['T02','T03','T04'],'memoq-cap-4':['G01','G02','G03','Q01'],'memoq-cap-5':['Q02','Q03','Q04','Q05'],'memoq-cap-6':['R01','R02','R05','S01'],'memoq-cap-7':['D01','D02','D03','D04'],'memoq-cap-8':['P01','P02','P03','P04','P05','P06','S01'],'memoq-cap-9':['N01','N02'],'memoq-cap-10':['C01','C02','O03'],'memoq-scenario-1-3':['D01','D02','D03','P01'],'memoq-scenario-1-4':['P06'],'memoq-scenario-1-5':['D01','D02','D03','P01'],'memoq-scenario-2-3':['Q02','Q03'],'memoq-scenario-2-4':['Q04'],'memoq-scenario-3-3':['Q06'],'memoq-scenario-3-5':['Q07'],'memoq-scenario-4-1':['R01'],'memoq-scenario-4-2':['R02'],'memoq-scenario-4-3':['R03'],'memoq-scenario-5-1':['T02'],'memoq-scenario-5-2':['T04'],'memoq-scenario-5-3':['T03'],'memoq-report-voice-advantage':['D05','N01','C03','D03'],'memoq-report-deployment-local':['O01','O02','N02'],'memoq-report-deployment-tms':['O03','C02','S02']}
    for sid,ids in obligations.items():
        actual={m['gate_id'] for m in ms if m['source_id']==sid and m['relation'] in ['requirement','metric']}
        req({'MQ-'+x for x in ids}<=actual,'source obligation hidden/removed: '+sid)
    for c in cs:
        req(c['gate_id'] in gd and c['applicability_id'] in pd,'dangling case/profile')
        req(c['fixture_state']=='specified-not-materialized' and c['current_result']=='unassessed','case evidence/fixture claim')
        req(not any(c[k] for k in ['artifact','tested_commit','reviewer']),'invented case artifact')
        req(bool(c['variation_setup']),'blank case variation')
        if c['corpus_size']:
            n=int(c['corpus_size']);req(str(n) in SIZES and c['late_id']==f'U{n-1:06}' and c['last_id']==f'U{n:06}' and c['expected_cardinality']==str(n),'incorrect N-bound identity/cardinality: '+c['case_id'])
        if c['source_case_id']:
            s=cd.get(c['source_case_id']);req(s is not None and s['gate_id']==c['source_gate_id'],'invalid source case')
            if s:
                for f in ['os','applicability_id','corpus_size','late_id','last_id','expected_cardinality','adapter','edit_variation']:
                    if f=='adapter' and c['gate_id']=='MQ-M-automation':
                        req(not s[f] and c[f] in ['desktop','CLI','MCP','server'],'invalid explicit automation adapter binding')
                    else:req(c[f]==s[f],'inherited dimension drift: '+f)
    def matrix(gid,fields,expected):
        actual=Counter(tuple(c[f] for f in fields) for c in cs if c['gate_id']=='MQ-'+gid)
        req(actual==Counter(expected),'matrix collapsed: '+gid)
    matrix('E04',['os','variation_setup'],itertools.product(['Windows','macOS','Linux'],['Japanese IME; popup open','Japanese IME; popup closed']))
    matrix('E05',['os','variation_setup'],((os,f'scale={sc}; theme={th}; mode={mo}; 1024x768') for os,sc,th,mo in itertools.product(['Windows','macOS','Linux'],[100,150,200],['light','dark'],['keyboard','screen-reader'])))
    for gid in ['T02','T03']:matrix(gid,['corpus_size','adapter'],itertools.product(SIZES,ROUTES))
    matrix('T04',['variation_setup'],((f'resource={r}; route={a}; destination={d}',) for r,a,d in itertools.product(['master-restricted','client-restricted','project-allowed'],['desktop','CLI','MCP','shared-service','package'],['absent','existing'])))
    matrix('G03',['variation_setup'],((f'permission={p}; route={a}',) for p,a in itertools.product(['modify-denied','modify-allowed','stale-after-grant'],['desktop','CLI','MCP','shared-service'])))
    matrix('Q01',['variation_setup'],((f'source={s}; target={t}',) for s,t in itertools.product(['server','host','servers'],['サーバー','サーヴァー','サーバ','別語'])))
    for gid,variations in {
        'T01':['flow-only: Query Yes.; Question./Next.; ID absent','ID-only: Query Yes.; Other./Else.; ID scene-A','combined: Query Yes.; Question./Next.; ID scene-A','no-context: Query Yes.; neighbors and ID absent'],
        'G01':['exact: server; host; servers; observer; serverless','prefix: server* on server; servers; serverless; observer','fuzzy: servre; server; unrelated pump','custom: ^servers?$ on server; servers; serverless','case-sensitive: US and us','case-insensitive: US and us'],
        'Q06':['a+20あ; enabled','a+20あ; disabled','combining é and emoji; enabled','RTL אבג; enabled'],
        'Q07':['same phase conflict','different phase intentional','cross-phase suppression plus within-phase conflict'],
        'R02':['file-based offline return','on-premises return'],
        'R03':['restart after proposals','restart after decisions','offline local-media handoff'],
        'P05':['no-op package handback','two-row-edit package handback'],
        'D04':['XLSX combined EN/FR','CSV combined EN/FR'],
    }.items():matrix(gid,['variation_setup'],((v,) for v in variations))
    for gid in ['D01','D02','D03','P01','P02','P03','P04']:matrix(gid,['adapter','edit_variation'],itertools.product(['desktop-export','project-save','CLI','MCP'],['no-op','two-row-edit']))
    for name in ['retrieval','latency']:matrix('M-'+name,['corpus_size','cache_mode'],itertools.product(SIZES,['cold','warm']))
    matrix('M-resources',['corpus_size','segment_count'],itertools.product(SIZES,['1000','10000','100000']))
    for name,langs in [('terminology',['en-ja','en-fr','en-en']),('qa',['ja','en','RTL'])]:matrix('M-'+name,['variation_setup','measurement'],itertools.product(['locale='+x+'; complete gold corpus' for x in langs],['quality','operator-correction-time']))
    matrix('M-cost',['cost_stratum','applicability_id'],[('desktop-only','tpro-local'),('LAN-team','tms'),('local-MT','local-mt'),('consented-cloud-MT','cloud-mt')])
    for mid in ['task-time','file-correctness','interoperability','resource-fidelity','review','accessibility','updates']:
        g=gd.get('MQ-M-'+mid,{})
        deps=g.get('gate_dependencies','').split(';')
        req(Counter(c['source_case_id'] for c in cs if c['gate_id']=='MQ-M-'+mid)==Counter(c['case_id'] for c in cs if c['gate_id'] in deps),'incomplete source-workflow measurements: '+mid)
    automation_source=[c for c in cs if c['gate_id'] in ['MQ-C01','MQ-C03']]
    matrix('M-automation',['source_case_id','adapter','measurement'],
           [(c['case_id'],'desktop','automation-baseline') for c in automation_source]+
           [(c['case_id'],route,'automation-interruption-'+boundary) for c,route,boundary in itertools.product(automation_source,['desktop','CLI','MCP','server'],['import','export','acknowledgement'])])
    for c in cs:
        if c['gate_id']=='MQ-M-automation':
            expected_profile={'MQ-C01':'connector','MQ-C03':'tpro-local'}.get(c['source_gate_id'])
            req(c['applicability_id']==expected_profile,'automation collapsed Connector/standalone applicability')
            boundary='none' if c['measurement']=='automation-baseline' else c['measurement'].removeprefix('automation-interruption-')
            req('route='+c['adapter'] in c['variation_setup'] and 'boundary='+boundary in c['variation_setup'],'automation tuple not bound in action variation')
    for gid in ['MQ-M-recovery','MQ-M-team']:
        action=gd.get(gid,{}).get('action','')
        for token in ['Tail-statistic override','all30 raw recovery durations','all360 durations','ceil(0.95*360)=342','not the median of operator ratios','draws12 operator IDs with replacement','all30 paired raw trials','Never resample individual trials','ratio must be<=0.75','upper95% CI<1','ceil(0.95*30*n)']:
            req(token in action,'tail statistic/control missing '+token+': '+gid)
    for cid,sg,pid,tokens in [
        ('MQ-P06-case-005','MQ-D01','format-XLSX',['recipe=XLSX-D2-extension','xl/worksheets/sheet1.xml','extLst/ext','cell="D2"','formal-KEEP','before dispatch','destination bytes KEEP']),
        ('MQ-P06-case-006','MQ-D02','format-DOCX',['recipe=DOCX-A-custom-property','docProps/custom.xml','property[@name="MQ-Voice-A"]','vt:lpwstr','formal-KEEP','before dispatch','destination bytes KEEP']),
    ]:
        c=cd.get(cid,{})
        req(c.get('source_gate_id')==sg and c.get('source_case_id')==sg+'-case-001' and c.get('applicability_id')==pid,'native preflight source binding missing: '+cid)
        req(c.get('measurement')=='required-native-recipe-acquisition-before-dispatch','native fault recipe acquisition omitted: '+cid)
        for token in tokens:req(token in c.get('variation_setup',''),'native fault recipe missing '+token+': '+cid)
    for gid,pid in [('D04','pm'),('Q05','pm'),('C01','connector'),('C02','tms'),('G03','tms'),('P05','format-package'),('R01','tpro-review')]:req(gd.get('MQ-'+gid,{}).get('applicability_id')==pid,'edition distinction collapsed: '+gid)
    for gid in ['S01','S02']:req(gd.get('MQ-'+gid,{}).get('gate_kind')=='scope-resolution','unknown scope removed')
    for gid,tokens in {'T01':['Flow-only','ID-only','combined','101%/102%'],'T02':['Exactly N','Unsupported metadata','cannot pass preservation'],'T04':['reject before file creation','existing destination byte-identical'],'Q01':['サーバー','サーバ','inflected'],'Q06':['a+20あ','Disabled'],'R01':['R01/R02','accuracy/major=5','R04'],'R02':['R01=訳一','R02=訳2','R03=正しい訳','R10=局所修正'],'R03':['offline','Both restarts'],'P05':['Native handback accepted','resources quarantined'],'D04':['EN Yes./No.','FR Oui./Non.','PM']}.items():
        for token in tokens:req(token in gd.get('MQ-'+gid,{}).get('observable_oracle',''),'lost concrete oracle '+token+': '+gid)
    # State-qualified prerequisites: exact evidence membership and acyclic acceptance graph.
    edges={};graph={}
    for g in gs:
        gid=g['gate_id']
        try:es=json.loads(g['prerequisites_json'])
        except (ValueError,TypeError):es=None
        req(isinstance(es,list),'malformed typed prerequisite: '+gid);edges[gid]=[]
        if not isinstance(es,list):continue
        for e in es:
            if not isinstance(e,dict) or set(e)!={'for_state','branch','gate_id','required_state','case_ids'}:req(False,'invalid edge schema');continue
            if e['for_state'] not in ['matched','exceeded'] or e['required_state'] not in ['matched','exceeded'] or e['branch'] not in ['always','ceiling']:req(False,'invalid edge state');continue
            req(e['branch']=='always' or e['for_state']=='exceeded','conditional matched prerequisite')
            ids=e['case_ids']
            if not isinstance(ids,list) or not ids or not all(isinstance(x,str) for x in ids):req(False,'edge needs concrete evidence cases');continue
            req(e['gate_id'] in gd and len(ids)==len(set(ids)) and all(x in cd and cd[x]['gate_id']==e['gate_id'] for x in ids),'edge evidence from wrong gate')
            graph.setdefault((gid,e['for_state']),set()).add((e['gate_id'],e['required_state']));edges[gid].append(e)
    def has(g,t,state='matched',required='matched',branch='always',selected=None):
        selected=selected if selected is not None else [c['case_id'] for c in cs if c['gate_id']==t]
        return any(e['gate_id']==t and e['for_state']==state and e['required_state']==required and e['branch']==branch and set(e['case_ids'])==set(selected) for e in edges.get(g,[]))
    for g in gs:
        for dep in g['gate_dependencies'].split(';'):
            if dep!='none':req(has(g['gate_id'],dep),'missing/weak implementation dependency: '+g['gate_id'])
        if g['gate_kind']=='metric':req(has(g['gate_id'],g['gate_id'],'exceeded'),'exceed bypasses match: '+g['gate_id'])
    for g,t,state,required,branch in [('M-interoperability','M-file-correctness','matched','matched','always'),('M-file-correctness','M-interoperability','exceeded','exceeded','always'),('M-resources','M-retrieval','matched','matched','always'),('M-resources','M-latency','matched','matched','always'),('M-latency','M-retrieval','matched','matched','always'),('M-linguistic','M-mt','exceeded','exceeded','ceiling'),('M-privacy','M-installation','exceeded','matched','always')]:req(has('MQ-'+g,'MQ-'+t,state,required,branch),'missing/weak cross-metric state edge: '+g)
    for g,source,branch in [('M-resource-fidelity',['MQ-T02','MQ-T03','MQ-G02'],'always'),('M-retrieval',['MQ-T03'],'ceiling')]:
        selected=[c['case_id'] for c in cs if c['gate_id']=='MQ-M-task-time' and c['source_gate_id'] in source]
        req(bool(selected) and has('MQ-'+g,'MQ-M-task-time','exceeded','exceeded',branch,selected),'wrong timed resource/context evidence subset: '+g)
    req('20%' not in gd.get('MQ-M-interoperability',{}).get('match_criterion',''),'timing superiority improperly gates match')
    done=set()
    def visit(n,active):
        if n in active:req(False,'typed prerequisite cycle');return
        if n in done:return
        for d in graph.get(n,[]):visit(d,active|{n})
        done.add(n)
    for n in graph:visit(n,set())
    return errors

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--self-test',action='store_true');args=parser.parse_args()
    data=[read('gates'),read('cases'),read('source-map'),read('applicability'),json.loads((HERE/'source-lock.json').read_text(encoding='utf-8'))]
    errors=check(*data)
    if errors:raise SystemExit('\n'.join(errors))
    rejected=[]
    def reject(label,fn):
        x=copy.deepcopy(data);fn(x)
        if not check(*x):raise SystemExit('accepted invalid mutation: '+label)
        rejected.append(label)
    def g(x,id):return next(g for g in x[0] if g['gate_id']=='MQ-'+id)
    if args.self_test:
        for c in data[1]:
            if c['gate_id'] in ['MQ-E04','MQ-T02','MQ-T03','MQ-T04','MQ-G03','MQ-Q01','MQ-D01','MQ-D02','MQ-D03','MQ-P01','MQ-P02','MQ-P03','MQ-P04','MQ-M-cost']:
                cid=c['case_id'];reject('missing tuple '+cid,lambda x,cid=cid:x[1].__setitem__(slice(None),[c for c in x[1] if c['case_id']!=cid]))
        reject('same-count duplicate permission tuple',lambda x:next(c for c in x[1] if c['gate_id']=='MQ-T04').update(variation_setup=next(c for c in x[1] if c['gate_id']=='MQ-T04' and 'existing' in c['variation_setup'])['variation_setup']))
        for c in data[1]:
            if c['gate_id']=='MQ-M-automation':
                cid=c['case_id']
                reject('missing automation route/boundary '+cid,lambda x,cid=cid:x[1].__setitem__(slice(None),[c for c in x[1] if c['case_id']!=cid]))
        reject('same-count duplicate automation boundary',lambda x:next(c for c in x[1] if c['gate_id']=='MQ-M-automation' and c['measurement']=='automation-interruption-import').update(measurement='automation-interruption-export'))
        reject('automation blank adapter',lambda x:next(c for c in x[1] if c['gate_id']=='MQ-M-automation').update(adapter=''))
        reject('standalone automation relabeled Connector',lambda x:next(c for c in x[1] if c['gate_id']=='MQ-M-automation' and c['source_gate_id']=='MQ-C03').update(applicability_id='connector'))
        for cid in ['MQ-P06-case-005','MQ-P06-case-006']:
            reject('native fault replaced by bilingual '+cid,lambda x,cid=cid:next(c for c in x[1] if c['case_id']==cid).update(variation_setup='unit A/mq-test:keep; broken paired g1'))
            reject('native fault detached from source '+cid,lambda x,cid=cid:next(c for c in x[1] if c['case_id']==cid).update(source_gate_id='MQ-P01',source_case_id='MQ-P01-case-001'))
        for gid in ['M-recovery','M-team']:
            # Update the action lock too: independent numeric tail controls must
            # reject the regression, rather than merely detecting unequal text.
            def median_regression(x,gid=gid):
                row=g(x,gid);row['action']=row['action'].replace('ceil(0.95*360)=342','median of12 operator medians');x[4]['metric_actions'][row['gate_id']]=row['action']
            reject('tail collapsed into medians '+gid,median_regression)
        for gid in ['T01','G01','Q06','Q07','R02','R03','P05','D04']:
            cid=next(c['case_id'] for c in data[1] if c['gate_id']=='MQ-'+gid)
            reject('missing semantic variant '+gid,lambda x,cid=cid:x[1].__setitem__(slice(None),[c for c in x[1] if c['case_id']!=cid]))
        reject('missing original source ID',lambda x:x[2].__setitem__(slice(None),[m for m in x[2] if m['source_id']!='memoq-scenario-5-3']))
        reject('PM combined export hidden as context',lambda x:[m.update(relation='evidence-context') for m in x[2] if m['gate_id']=='MQ-D04' and m['source_id']=='memoq-cap-7'])
        reject('Content Connector attributed to standalone',lambda x:g(x,'C01').update(applicability_id='tpro-local'))
        reject('PM export attributed to standalone',lambda x:g(x,'D04').update(applicability_id='tpro-local'))
        reject('VTT report-only job removed',lambda x:x[0].__setitem__(slice(None),[r for r in x[0] if r['gate_id']!='MQ-D05']))
        reject('invented native success',lambda x:g(x,'P05').update(current_result='matched',artifact='imaginary.zip'))
        reject('N=100001 replaced with one million IDs',lambda x:next(c for c in x[1] if c['gate_id']=='MQ-T02' and c['corpus_size']=='100001').update(last_id='U1000000',expected_cardinality='1000000'))
        reject('original source text edited',lambda x:x[2][0].update(source_excerpt='replacement'))
        reject('source lock tampered',lambda x:x[4]['files'].update({'docs/competitive/memoq.md':'0'*64}))
        reject('lost original workload controls',lambda x:g(x,'M-cost').update(action='Compare license price only.'))
        reject('lost quality adjudication',lambda x:g(x,'M-qa').update(action='Count passing checks.'))
        reject('wrong native DOCX owner',lambda x:g(x,'D02').update(primary_owner='L06'))
        reject('generic duplicate action',lambda x:g(x,'D02').update(action=g(x,'D01')['action']))
        reject('unsupported conversion silently passes',lambda x:g(x,'T02').update(observable_oracle='Exactly N text pairs are enough.'))
        def mutate_edge(x,consumer,target,fn):
            gate=g(x,consumer);es=json.loads(gate['prerequisites_json']);e=next(e for e in es if e['gate_id']=='MQ-'+target);fn(es,e);gate['prerequisites_json']=json.dumps(es)
        reject('missing typed edge',lambda x:mutate_edge(x,'M-file-correctness','M-interoperability',lambda es,e:es.remove(e)))
        reject('untyped edge',lambda x:mutate_edge(x,'M-file-correctness','M-interoperability',lambda es,e:e.pop('required_state')))
        reject('invalid state',lambda x:mutate_edge(x,'M-file-correctness','M-interoperability',lambda es,e:e.update(required_state='partial')))
        reject('weakened ceiling timing',lambda x:mutate_edge(x,'M-file-correctness','M-interoperability',lambda es,e:e.update(required_state='matched')))
        reject('real state cycle',lambda x:mutate_edge(x,'M-interoperability','M-file-correctness',lambda es,e:e.update(required_state='exceeded')))
        reject('unrelated resource timing win',lambda x:mutate_edge(x,'M-resource-fidelity','M-task-time',lambda es,e:e.update(case_ids=[next(c['case_id'] for c in x[1] if c['gate_id']=='MQ-M-task-time' and c['source_gate_id']=='MQ-E01')])) )
        reject('match requires timing superiority',lambda x:g(x,'M-interoperability').update(match_criterion='Every workflow must be20% faster.'))
    print(json.dumps(dict(validation='PASS: structural proposal only; independent semantic and runtime review pending',original_inventory_rows=424,original_memoq_ids=35,gates_by_kind=dict(Counter(g['gate_kind'] for g in data[0])),cases=len(data[1]),profiles=len(data[3]),source_edges=len(data[2]),typed_edges=sum(len(json.loads(g['prerequisites_json'])) for g in data[0]),successful_observations=0,rejected_mutations=len(rejected),mutation_labels=rejected),indent=2))

if __name__=='__main__':main()
