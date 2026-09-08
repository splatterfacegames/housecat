"""Validate Swordfish v2.1 authoring structure; never certifies product or rival results."""
from pathlib import Path
from collections import Counter
import argparse
import copy
import csv
import hashlib
import itertools
import json

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[4]
SIZES=[1000,100000,100001,1000000,10000000]
ROUTES=['desktop','CLI','MCP']
SYSTEMS=['Windows-x64','macOS-Intel','macOS-Apple-Silicon','Linux-Ubuntu-24.04-LTS']
VERSIONS=['1.0','1.1','1.2','2.0','2.1','2.2']
FIXED_HASHES={'docs/competitive/requirements.csv':'6b2e5cdf58a1eddc4bdf1c2f04924f7b664878f597c777ebb38c81d6bfbb4984','docs/competitive/swordfish.md':'83409f555b80ff9362ef869d9663e0fe3b5515aa059c6c663f62ef3ccc822ca0'}
def read(path):
    with path.open(encoding='utf-8-sig',newline='') as f:return list(csv.DictReader(f))
INVENTORY=read(ROOT/'docs/competitive/requirements.csv')
SOURCES={r['requirement_id']:r for r in INVENTORY if r['requirement_id'].startswith('swordfish-')}
REPORT=(ROOT/'docs/competitive/swordfish.md').read_text(encoding='utf-8')
PLAN=(ROOT/'ATTACK_PLAN.md').read_text(encoding='utf-8')
PILOT=ROOT/'tests/acceptance/competitive/ledger-pilot'
SCHEMAS={name:list(read(PILOT/ref)[0]) for name,ref in [('gates.csv','cafetran-gates.csv'),('cases.csv','cases.csv'),('applicability.csv','applicability.csv'),('source-map.csv','source-map.csv')]}
XG=[f'SF-X{i:02}' for i in range(1,7)]
DG=[f'SF-D{i:02}' for i in range(1,12)]
CAPMAP={1:XG,2:XG+['SF-Q01'],3:['SF-T01','SF-T02'],4:['SF-G01','SF-G02','SF-G03','SF-G04'],5:[f'SF-S{i:02}' for i in range(1,6)],6:DG[:3],7:DG+['SF-D12','SF-U01'],8:['SF-T02','SF-T03'],9:['SF-O01','SF-O02'],10:['SF-O02','SF-O03'],11:['SF-A01','SF-A02','SF-A03','SF-O04']}
TIME_IDS=['SF-'+x for x in ['Q01','G01','G02','G03','G04','T01','T03','S01','S02','S03','O04','K01']]
RESOURCE_IDS=['SF-'+x for x in ['G01','G02','G03','G04','T01','T04','S01','S02','S03','S05']]
def check(gates,cases,profiles,mapping,lock):
    errors=[]
    def req(ok,msg):
        if not ok:errors.append(msg)
    req(lock.get('files')==FIXED_HASHES,'immutable source lock weakened')
    for p,digest in FIXED_HASHES.items():req(hashlib.sha256((ROOT/p).read_bytes()).hexdigest()==digest,'immutable source changed: '+p)
    req(len(INVENTORY)==lock.get('inventory_rows')==424,'original inventory denominator drift')
    req(lock.get('swordfish_inventory_ids')==sorted(SOURCES) and len(SOURCES)==32,'original Swordfish ID set drift')
    req(lock.get('schema_version')=='2.1' and lock.get('schemas')==SCHEMAS,'accepted v2.1 schemas changed')
    for name,rows in [('gates.csv',gates),('cases.csv',cases),('applicability.csv',profiles),('source-map.csv',mapping)]:
        req(bool(rows) and all(list(r)==SCHEMAS[name] for r in rows),name+' column schema drift')
    byid={r['gate_id']:r for r in gates};bycase={r['case_id']:r for r in cases};pids={p['applicability_id'] for p in profiles}
    req(len(byid)==len(gates),'duplicate gate');req(len(bycase)==len(cases),'duplicate case');req(len(pids)==len(profiles),'duplicate profile')
    for p in profiles:
        req(all(p[k].strip() for k in SCHEMAS['applicability.csv']),'empty applicability context')
        req('unknown' in p['version'].lower(),'invented known Swordfish build')
    for g in gates:
        gid=g['gate_id']
        req(gid.startswith('SF-'),'wrong gate prefix');req(g['gate_kind'] in ['implementation','metric','scope-resolution'],'invalid gate kind')
        req(g['relevance']=='required','silent exclusion '+gid)
        req(g['current_result']=='unassessed' and g['dispatch_review']=='pending-L00-L15','unsupported success/dispatch '+gid)
        req(g['fixture_state']=='specified-not-materialized','invented fixture acquisition '+gid)
        req(not any(g[k] for k in ['artifact','tested_commit','reviewer']),'invented evidence '+gid)
        req(g['applicability_id'] in pids,'missing profile '+gid)
        for field in ['user_job','fixture_setup','action','observable_oracle','match_criterion','exceed_criterion','contract_dependencies','aggregation_rule','external_blocker','rival_edition_entitlement']:
            req(len(g[field].strip())>=15,'nonconcrete '+field+' '+gid)
        req(g['primary_owner'] in [f'L{i:02}' for i in range(1,15)],'invalid owner '+gid)
        req(g['primary_owner'] not in g['support_owners'].split(';'),'primary repeated as support '+gid)
        req(all(o in [f'L{i:02}' for i in range(1,15)] for o in filter(None,g['support_owners'].split(';'))),'invalid support '+gid)
        req(any(c['gate_id']==gid for c in cases),'no observations '+gid)
        req(any(m['gate_id']==gid for m in mapping),'no source '+gid)
        if g['gate_kind']=='implementation':req(bool(g['metric_gate_ids']),'implementation without metric '+gid)
        for mid in filter(None,g['metric_gate_ids'].split(';')):req(mid in byid and byid[mid]['gate_kind']=='metric','invalid metric link '+gid)
        if g['gate_kind']=='metric':
            req(g['primary_owner']=='L01','wrong metric owner '+gid)
            req('95%' in g['exceed_criterion'] and any(ch.isdigit() for ch in g['match_criterion']),'missing numeric/statistical predicates '+gid)
            req(g['observable_oracle']=='MATCH: '+g['match_criterion']+' EXCEED: '+g['exceed_criterion'],'rendered match/exceed mismatch '+gid)
            for term in ['Preregister','Same isolated paired hardware/OS','10000 paired bootstrap','seed20260908','Holm','held-out','Zero rival denominator']:
                req(term in g['action'],'lost measurement control '+term+' '+gid)
    req(len({g['action'] for g in gates})==len(gates),'generic duplicated action')
    req(len({g['observable_oracle'] for g in gates})==len(gates),'generic duplicated oracle')
    represented=set()
    for m in mapping:
        req(m['gate_id'] in byid,'dangling source edge')
        req(m['relation'] in ['requirement','fixture','baseline-context','evidence-context','metric'],'invalid relation')
        req(bool(m['covered_clause']) and m['covered_clause'] in m['source_excerpt'],'nonverbatim covered clause')
        req(hashlib.sha256(m['source_excerpt'].encode()).hexdigest()==m['source_sha256'],'source excerpt hash drift')
        if m['source_kind']=='immutable-inventory':
            original=SOURCES.get(m['source_id']);represented.add(m['source_id'])
            req(original is not None and m['source_excerpt']==original['source wording'],'changed original source text')
            req('docs/competitive/swordfish.md' in m['source_location'],'wrong source location')
        else:
            req(m['source_kind'] in ['report-context','plan-context'],'unknown contextual source kind')
            req(m['source_excerpt'] in (REPORT if m['source_kind']=='report-context' else PLAN),'context absent from actual source')
    req(represented==set(SOURCES),'source ID coverage incomplete')
    for n,needed in CAPMAP.items():
        actual={m['gate_id'] for m in mapping if m['source_id']==f'swordfish-cap-{n}' and m['relation']=='requirement'}
        req(set(needed)<=actual,'capability job reduction '+str(n))
    for sid,needed in {'swordfish-scenario-1-3':XG,'swordfish-scenario-2-3':['SF-D01','SF-D02','SF-D04'],'swordfish-scenario-2-4':['SF-D12']+DG,'swordfish-scenario-3-3':['SF-S01','SF-S02','SF-S03','SF-S04'],'swordfish-scenario-4-3':['SF-G01','SF-G02'],'swordfish-scenario-5-3':['SF-T01'],'swordfish-scenario-5-4':['SF-T04']}.items():
        actual={m['gate_id'] for m in mapping if m['source_id']==sid and m['relation']=='requirement'}
        req(set(needed)<=actual,'scenario conjunction hidden '+sid)
    for sid,needed in {'swordfish-report-limits-1':['SF-V01'],'swordfish-report-limits-2':['SF-O04','SF-O05'],'swordfish-report-limits-3':['SF-A01','SF-A02','SF-O02','SF-O03']}.items():
        req(set(needed)<={m['gate_id'] for m in mapping if m['source_id']==sid and m['relation']=='requirement'},'material footer job lost '+sid)
    owner={**{g:'L06' for g in XG},**{g:'L07' for g in DG[:9]},**{g:'L08' for g in DG[9:]},**{f'SF-S{i:02}':'L09' for i in range(1,6)},**{f'SF-G{i:02}':'L05' for i in range(1,5)},**{f'SF-T{i:02}':'L04' for i in range(1,5)},'SF-Q01':'L03','SF-K01':'L11','SF-O01':'L13','SF-O02':'L14','SF-O03':'L14','SF-O04':'L13','SF-O05':'L13','SF-V01':'L12','SF-U01':'L01'}
    for gid,lane in owner.items():req(gid in byid and byid[gid]['primary_owner']==lane,'job ownership drift '+gid)
    req(byid.get('SF-U01',{}).get('gate_kind')=='scope-resolution','unknown format scope erased')
    variations={}
    for c in cases:
        cid=c['case_id'];req(c['gate_id'] in byid and c['applicability_id'] in pids,'dangling case/profile '+cid)
        req(c['current_result']=='unassessed' and c['fixture_state']=='specified-not-materialized','invented case result/fixture '+cid)
        req(not any(c[k] for k in ['artifact','tested_commit','reviewer']),'invented case evidence '+cid)
        try:variations[cid]=json.loads(c['variation_setup']);req(isinstance(variations[cid],dict) and bool(variations[cid]),'nonconcrete tuple '+cid)
        except (ValueError,TypeError):errors.append('invalid case JSON '+cid);variations[cid]={}
        if c['corpus_size']:
            try:
                n=int(c['corpus_size']);req(n in SIZES and c['late_id']==f'SF{n-1:08}' and c['last_id']==f'SF{n:08}' and c['expected_cardinality']==str(n),'N-bound cardinality/IDs drift '+cid)
            except ValueError:errors.append('invalid N '+cid)
        if c['source_case_id']:
            s=bycase.get(c['source_case_id']);req(s is not None and s['gate_id']==c['source_gate_id'],'invalid source observation '+cid)
            if s:
                for f in ['os','applicability_id','corpus_size','late_id','last_id','expected_cardinality','adapter','edit_variation']:req(c[f]==s[f],'source dimension drift '+f+' '+cid)
        if c['source_gate_id']:req(c['source_gate_id'] in byid,'unknown source gate '+cid)
    def rows(gid):return [c for c in cases if c['gate_id']==gid]
    def matrix(gid,fields,expected):
        actual=Counter(tuple(c[f[1:]] if f.startswith('@') else variations[c['case_id']].get(f) for f in fields) for c in rows(gid))
        req(actual==Counter(expected),'required matrix collapsed '+gid+' '+str(fields))
    for gid,v in zip(XG,VERSIONS):
        matrix(gid,['version','@adapter','@edit_variation'],itertools.product([v],ROUTES,['no-op','single-edit']))
        pair,solo=('g','x') if v.startswith('1') else ('pc','ph')
        for c in rows(gid):
            expected=f'<{pair} id="g1">Old <{solo} id="x2"/> valve</{pair}>' if c['edit_variation']=='no-op' else f'<{pair} id="g1">弁を<{solo} id="x2"/>開く</{pair}>'
            req(c['expected_target']==expected,'XLIFF mixed-content target oracle drift '+c['case_id'])
    for gid,fmt in zip(DG,['custom-XML','DITA','DocBook','DOCX','XLSX','PPTX','HTML','InDesign','MIF','subtitles','localization']):matrix(gid,['format','@adapter','@edit_variation'],itertools.product([fmt],ROUTES,['no-op','single-edit']))
    for gid in ['SF-T01','SF-T02']:matrix(gid,['@corpus_size','@adapter','pair'],itertools.product(map(str,SIZES),ROUTES,['en-ja','en-fr']))
    matrix('SF-T04',['resource','@adapter','destination'],itertools.product(['master-restricted','client-restricted','project-allowed'],ROUTES+['shared-service'],['absent','existing']))
    for gid in ['SF-G01','SF-G03','SF-G04']:
        matrix(gid,['input_dialect','pair','@adapter','output_dialect'],[(v,p,r,'TMX' if gid=='SF-G04' else v) for v,p,r in itertools.product(['v2','v3'],['en-ja','en-fr'],ROUTES)])
    matrix('SF-G02',['input_dialect','output_dialect','pair','@adapter'],itertools.product(['v2','v3'],['v2','v3'],['en-ja','en-fr'],ROUTES))
    matrix('SF-S01',['locale','@adapter'],itertools.product(['en','ja'],ROUTES))
    for c in rows('SF-S01'):
        v=variations[c['case_id']];expected=['Dr. Ada checks ID. 42.',' Open valve!'] if v.get('locale')=='en' else ['弁を開く。','圧力を確認！']
        offset=0;spans=[]
        for s in expected:end=offset+len(s.encode());spans.append([offset,end]);offset=end
        req(v.get('expected_segments')==expected and v.get('input')==''.join(expected) and v.get('utf8_spans')==spans,'SRX boundary/UTF8 oracle drift')
    matrix('SF-S02',['mode'],[(m,) for m in ['paragraph','custom-sentence']])
    matrix('SF-S03',['locale'],[('en',),('ja',)])
    matrix('SF-S04',['malformed'],[('xml',),('regex',),('version',)])
    matrix('SF-S05',['locale'],[('en',),('ja',)])
    matrix('SF-Q01',['mode','locale'],itertools.product(['enabled-repair','disabled'],['ja','ar','combining-latin']))
    matrix('SF-D12',['input'],[('unknown-extension',),('unsupported-native-construct',)])
    matrix('SF-T03',['@adapter','mode'],itertools.product(ROUTES,['exact-only','fuzzy-enabled','selected-MT-enabled']))
    matrix('SF-A01',['@adapter','endpoint'],itertools.product(ROUTES,['loopback-Ollama','LAN-Ollama']))
    matrix('SF-A02',['@adapter','mode','provider'],itertools.product(ROUTES,['selected-provider','cloud-disabled'],['required-identity-unresolved']))
    matrix('SF-A03',['@adapter','fault'],itertools.product(ROUTES,['HTTP503','malformed-JSON','timeout','cancel-before-B','late-A']))
    matrix('SF-V01',['scope'],[(s,) for s in ['formal/early','casual/late','missing-scope']])
    matrix('SF-K01',['@os','popup','scale','theme','layout','assist'],itertools.product(SYSTEMS,['open','closed'],['100','150','200'],['light','dark'],['small','dual'],['keyboard','screen-reader']))
    req(all(c['expected_target']=='前日本語後' and c['replacement_start_utf8']=='3' and c['replacement_end_utf8']=='3' for c in rows('SF-K01')),'IME expected insertion lost')
    matrix('SF-O01',['users','schedule'],itertools.product([2,5,25],['valid-read','wrong-credentials','denied-write','stale-write','disconnect-retry']))
    matrix('SF-O02',['@os'],[(o,) for o in SYSTEMS])
    matrix('SF-O03',['@os','path'],itertools.product(SYSTEMS,['fresh-install','upgrade','interrupted-upgrade','backup-restore','rollback','uninstall-retain']))
    matrix('SF-O04',['@adapter','mode'],itertools.product(ROUTES,['normal','interrupted-resume','restricted-export']))
    matrix('SF-O05',['mode'],[(m,) for m in ['source-update','target-conflict','retry']])
    matrix('SF-U01',['unresolved_family'],[(f,) for f in ['Office','HTML','InDesign','MIF','subtitles','localization']])
    for gid in ['SF-M-retrieval','SF-M-latency']:matrix(gid,['@corpus_size','@cache_mode','pair','query_family'],itertools.product(map(str,SIZES),['cold','warm'],['en-ja','en-fr'],['exact-context','fuzzy','concordance']))
    matrix('SF-M-resources',['@corpus_size','@segment_count'],itertools.product(map(str,SIZES),['1000','10000','100000']))
    matrix('SF-M-terminology',['dialect','pair','@measurement'],itertools.product(['v2','v3'],['en-ja','en-fr'],['quality','operator-correction-time']))
    matrix('SF-M-qa',['locale','@measurement'],itertools.product(['ja','ar','combining-latin'],['quality','operator-correction-time']))
    matrix('SF-M-linguistic',['@applicability_id','pair'],itertools.product(['local-ai','cloud-ai'],['en-ja','en-fr']))
    matrix('SF-M-privacy',['@os','@applicability_id'],itertools.product(SYSTEMS,['desktop','remote-tm','local-ai','cloud-ai']))
    recovery=[]
    for c in cases:
        v=variations[c['case_id']];gid=c['gate_id']
        if (gid=='SF-T01' and c['corpus_size']=='100001' and v.get('pair')=='en-ja') or (gid=='SF-T03' and v.get('mode')=='exact-only') or (gid=='SF-A03' and v.get('fault')=='HTTP503') or (gid=='SF-O01' and v.get('users')==2 and v.get('schedule')=='stale-write') or (gid=='SF-O03' and v.get('path')=='upgrade') or (gid=='SF-O04' and v.get('mode')=='normal') or (gid=='SF-O05' and v.get('mode')=='source-update'):recovery.append(c['case_id'])
    matrix('SF-M-recovery',['@source_case_id','fault','cycles'],itertools.product(recovery,['before-commit','after-ack','disk-full','stale-reply'],[1000]))
    matrix('SF-M-cost',['@cost_stratum','@applicability_id'],[('desktop-only','desktop'),('LAN-TM','remote-tm'),('local-MT','local-ai'),('consented-cloud-MT','cloud-ai')])
    for c in rows('SF-M-cost'):req(variations[c['case_id']]==dict(words=100000,projects=10,users=2,months=36),'cost workload drift')
    inherited={'SF-M-task-time':TIME_IDS,'SF-M-file-correctness':XG+DG,'SF-M-interoperability':XG+DG,'SF-M-resource-fidelity':RESOURCE_IDS,'SF-M-team':['SF-O01'],'SF-M-automation':['SF-O04','SF-O05','SF-T03','SF-A03'],'SF-M-installation':['SF-O03'],'SF-M-accessibility':['SF-K01']}
    for gid,ids in inherited.items():
        req(Counter(c['source_case_id'] for c in rows(gid))==Counter(c['case_id'] for c in cases if c['gate_id'] in ids),'missing/wrong measured source cohort '+gid)
    expected_deps={**inherited,'SF-M-installation':['SF-O03','SF-O02'],'SF-M-retrieval':['SF-T02','SF-V01'],'SF-M-latency':['SF-T02'],'SF-M-resources':['SF-T02'],'SF-M-terminology':['SF-G01','SF-G02','SF-G03','SF-G04'],'SF-M-qa':['SF-Q01'],'SF-M-linguistic':['SF-A01','SF-A02','SF-V01'],'SF-M-recovery':['SF-T01','SF-T03','SF-A03','SF-O01','SF-O03','SF-O04','SF-O05'],'SF-M-privacy':['SF-O02','SF-A01','SF-A02','SF-T04'],'SF-M-cost':['SF-O02','SF-O03','SF-O01','SF-A01','SF-A02'],'SF-S03':['SF-S01']}
    for gid,deps in expected_deps.items():req(set(byid[gid]['gate_dependencies'].split(';'))==set(deps),'required implementation prerequisite removed '+gid)
    for gid,terms in {'SF-G02':['vanne de commande','制御弁','cannot pass preservation until resolved'],'SF-G03':['recognized','C2','TBX'],'SF-G04':['whole-glossary','TMX','recognized-term TBX'],'SF-T01':['100001','exactly N','size error','not a matched'],'SF-D02':['two topics','offline'],'SF-M-terminology':['100','SENTENCES','Two linguists','clean/failed'],'SF-M-qa':['200','Two independent reviewers','clean','25%'],'SF-M-recovery':['1000','durable boundary'],'SF-M-linguistic':['120','Three qualified','95%','30%'],'SF-M-cost':['100000','10 projects','2 users','36 months','+/-20%','API tokens','hourly rate'],'SF-M-installation':['100-hour','5 clean paired'],'SF-M-interoperability':['0.80','95%']}.items():
        text=' '.join(byid.get(gid,{}).values())
        for term in terms:req(term in text,'lost concrete control '+gid+' '+term)
    req('20%' not in byid['SF-M-interoperability']['match_criterion'] and '0.80' not in byid['SF-M-interoperability']['match_criterion'],'match wrongly requires superiority')
    for gid,tokens in {'task-time':['0.80','upper95%','p95'],'retrieval':['20%','zero wrong-top1','SF-M-task-time'],'latency':['0.80','p99','noise'],'resources':['20%','5%'],'terminology':['25%','.80','zero false positives'],'qa':['25%','.80','zero FP'],'linguistic':['30%','20%'],'recovery':['.75','95%'],'team':['.80','.75'],'automation':['.75'],'privacy':['.80'],'installation':['.80'],'accessibility':['.80'],'cost':['.75','+/-20%']}.items():
        for token in tokens:req(token in byid['SF-M-'+gid]['exceed_criterion'],'numerical/ceiling threshold weakened SF-M-'+gid+' '+token)
    # Acyclic state graph with exact evidence subsets. A gate-level cycle may be a valid state-level chain.
    esby={};graph={};fields={'for_state','branch','gate_id','required_state','case_ids'}
    for g in gates:
        try:es=json.loads(g['prerequisites_json'])
        except (ValueError,TypeError):es=None
        req(isinstance(es,list),'invalid typed prerequisites '+g['gate_id']);valid=[]
        for e in es if isinstance(es,list) else []:
            if not isinstance(e,dict) or set(e)!=fields:errors.append('missing typed fields');continue
            if e['for_state'] not in ['matched','exceeded'] or e['required_state'] not in ['matched','exceeded'] or e['branch'] not in ['always','ceiling']:errors.append('invalid typed state');continue
            req(e['branch']!='ceiling' or e['for_state']=='exceeded','conditional match forbidden')
            req(e['gate_id'] in byid,'dangling typed gate')
            cs=e['case_ids']
            if not isinstance(cs,list) or not cs or not all(isinstance(cid,str) for cid in cs):errors.append('empty/malformed evidence subset');continue
            req(len(cs)==len(set(cs)),'duplicate evidence case')
            req(all(cid in bycase and bycase[cid]['gate_id']==e['gate_id'] for cid in cs),'typed evidence belongs to wrong gate')
            graph.setdefault((g['gate_id'],e['for_state']),set()).add((e['gate_id'],e['required_state']));valid.append(e)
        esby[g['gate_id']]=valid
        req(len({(e['for_state'],e['branch'],e['gate_id'],e['required_state']) for e in valid})==len(valid),'duplicate typed edge')
    def need(gid,target,required='matched',state='matched',branch='always',selected=None):
        expected=selected if selected is not None else [c['case_id'] for c in rows(target)]
        req(any(e['gate_id']==target and e['required_state']==required and e['for_state']==state and e['branch']==branch and set(e['case_ids'])==set(expected) for e in esby.get(gid,[])),'missing/weakened typed prerequisite '+gid+' -> '+target+':'+required)
    for g in gates:
        for dep in g['gate_dependencies'].split(';'):
            if dep!='none':need(g['gate_id'],dep)
        if g['gate_kind']=='metric':need(g['gate_id'],g['gate_id'],state='exceeded')
    need('SF-M-interoperability','SF-M-file-correctness')
    need('SF-M-file-correctness','SF-M-interoperability','exceeded','exceeded')
    timed_resource=[c['case_id'] for c in rows('SF-M-task-time') if c['source_gate_id'] in ['SF-'+x for x in ['G01','G02','G03','G04','T01','S01','S02','S03']]]
    need('SF-M-resource-fidelity','SF-M-task-time','exceeded','exceeded',selected=timed_resource)
    need('SF-M-retrieval','SF-M-task-time','exceeded','exceeded','ceiling',[c['case_id'] for c in rows('SF-M-task-time') if c['source_gate_id'] in ['SF-T01','SF-T03']])
    need('SF-M-latency','SF-M-retrieval');need('SF-M-resources','SF-M-retrieval');need('SF-M-resources','SF-M-latency')
    need('SF-M-privacy','SF-M-installation',state='exceeded')
    for t in ['SF-M-linguistic','SF-M-team','SF-M-privacy','SF-M-installation']:need('SF-M-cost',t)
    def visit(n,active,done):
        if n in active:errors.append('typed state cycle');return
        if n in done:return
        for d in graph.get(n,set()):visit(d,active|{n},done)
        done.add(n)
    done=set()
    for n in graph:visit(n,set(),done)
    return errors

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--self-test',action='store_true');args=parser.parse_args()
    inputs=[read(HERE/n) for n in ['gates.csv','cases.csv','applicability.csv','source-map.csv']]+[json.loads((HERE/'source-lock.json').read_text(encoding='utf-8'))]
    errors=check(*inputs)
    if errors:raise SystemExit('\n'.join(errors))
    rejected=[]
    if args.self_test:
        def reject(label,change):
            altered=copy.deepcopy(inputs);change(altered)
            if not check(*altered):raise SystemExit('ACCEPTED INVALID MUTATION: '+label)
            rejected.append(label)
        def g(x,gid):return next(r for r in x[0] if r['gate_id']==gid)
        def change_edge(x,consumer,target,op):
            row=g(x,consumer);es=json.loads(row['prerequisites_json']);e=next(e for e in es if e['gate_id']==target);op(es,e);row['prerequisites_json']=json.dumps(es)
        reject('missing original ID',lambda x:x[3].__setitem__(slice(None),[m for m in x[3] if m['source_id']!='swordfish-scenario-5-4']))
        reject('altered source lock',lambda x:x[4]['files'].update({'docs/competitive/swordfish.md':'0'*64}))
        reject('invented source text',lambda x:x[3][0].update(source_excerpt='Reduced source'))
        reject('hidden TBX recognized export',lambda x:[m.update(relation='evidence-context') for m in x[3] if m['source_id']=='swordfish-cap-4' and m['gate_id']=='SF-G03'])
        reject('missing footer Git obligation',lambda x:x[3].__setitem__(slice(None),[m for m in x[3] if not(m['source_id']=='swordfish-report-limits-2' and m['gate_id']=='SF-O05')]))
        reject('DOCX wrong owner',lambda x:g(x,'SF-D04').update(primary_owner='L06'))
        reject('unknown format scope erased',lambda x:g(x,'SF-U01').update(gate_kind='implementation'))
        reject('unsupported matched claim',lambda x:g(x,'SF-X01').update(current_result='matched'))
        reject('invented fixture',lambda x:x[1][0].update(fixture_state='materialized'))
        reject('invented evidence',lambda x:x[1][0].update(artifact='fake.png'))
        reject('repeated generic action',lambda x:x[0][1].update(action=x[0][0]['action']))
        # Remove every observed tuple in key rival matrices, not merely a count sample.
        guarded=set(XG+DG+['SF-T01','SF-T02','SF-T04','SF-G01','SF-G02','SF-G03','SF-G04','SF-S01','SF-S02','SF-S03','SF-S04','SF-S05','SF-K01','SF-O01','SF-O02','SF-O03','SF-U01','SF-M-cost'])
        for c in inputs[1]:
            if c['gate_id'] in guarded:
                cid=c['case_id'];reject('missing tuple '+cid,lambda x,cid=cid:x[1].__setitem__(slice(None),[r for r in x[1] if r['case_id']!=cid]))
        for gid in ['SF-T01','SF-G02','SF-T04','SF-K01','SF-O03']:
            cs=[c for c in inputs[1] if c['gate_id']==gid];a,b=cs[:2]
            reject('duplicate tuple '+gid,lambda x,a=a,b=b:next(c for c in x[1] if c['case_id']==a['case_id']).update({k:b[k] for k in ['variation_setup','os','adapter','corpus_size','edit_variation']}))
        reject('wrong N100001 cardinality',lambda x:next(c for c in x[1] if c['gate_id']=='SF-T01' and c['corpus_size']=='100001').update(expected_cardinality='100000'))
        reject('escaped XLIFF inline target',lambda x:next(c for c in x[1] if c['gate_id']=='SF-X05').update(expected_target='&lt;pc&gt;弁を開く&lt;/pc&gt;'))
        reject('lost Dr/custom-prefix boundary',lambda x:next(c for c in x[1] if c['gate_id']=='SF-S01').update(variation_setup=json.dumps(dict(locale='en',input='Dr. Ada',expected_segments=['Dr.',' Ada'],utf8_spans=[[0,3],[3,7]]))))
        reject('TMX conversion falsely passes',lambda x:g(x,'SF-T01').update(observable_oracle='N units exported',match_criterion='N units exported'))
        for gid in ['SF-M-qa','SF-M-terminology','SF-M-cost']:
            reject('lost corpus/adjudication/cost controls '+gid,lambda x,gid=gid:g(x,gid).update(action='Measure work with no further controls.'))
        reject('missing resource export timing',lambda x:x[1].__setitem__(slice(None),[c for c in x[1] if not(c['gate_id']=='SF-M-task-time' and c['source_gate_id']=='SF-T01' and c['corpus_size']=='100001')]))
        reject('missing recovery fault',lambda x:x[1].remove(next(c for c in x[1] if c['gate_id']=='SF-M-recovery')))
        reject('missing local linguistic cohort',lambda x:x[1].remove(next(c for c in x[1] if c['gate_id']=='SF-M-linguistic' and c['applicability_id']=='local-ai')))
        reject('missing model fault',lambda x:x[1].remove(next(c for c in x[1] if c['gate_id']=='SF-A03' and 'late-A' in c['variation_setup'])))
        reject('removed implementation prerequisite',lambda x:g(x,'SF-M-cost').update(gate_dependencies='SF-O02'))
        reject('weakened task-time threshold',lambda x:g(x,'SF-M-task-time').update(exceed_criterion='Each case median time ratio<=0.99 and input ratio<=0.99, upper95% ratioCI<1; quality and p95 noninferior.'))
        reject('missing typed exceed edge',lambda x:change_edge(x,'SF-M-file-correctness','SF-M-interoperability',lambda es,e:es.remove(e)))
        reject('untyped prerequisite',lambda x:change_edge(x,'SF-M-file-correctness','SF-M-interoperability',lambda es,e:e.pop('required_state')))
        reject('invalid prerequisite state',lambda x:change_edge(x,'SF-M-file-correctness','SF-M-interoperability',lambda es,e:e.update(required_state='partial')))
        reject('weakened superiority prerequisite',lambda x:change_edge(x,'SF-M-file-correctness','SF-M-interoperability',lambda es,e:e.update(required_state='matched')))
        reject('real state cycle',lambda x:change_edge(x,'SF-M-interoperability','SF-M-file-correctness',lambda es,e:e.update(required_state='exceeded')))
        reject('wrong resource time subset',lambda x:change_edge(x,'SF-M-resource-fidelity','SF-M-task-time',lambda es,e:e.update(case_ids=[next(c['case_id'] for c in x[1] if c['gate_id']=='SF-M-task-time' and c['source_gate_id']=='SF-Q01')])) )
        reject('match requires speed gain',lambda x:g(x,'SF-M-interoperability').update(match_criterion='Requires20% improvement'))
    gates,cases,profiles,mapping,_=inputs
    print(json.dumps(dict(validation='PASS: structural authoring only; independent semantic review and all product/rival outcomes pending',original_inventory_rows=424,original_swordfish_ids=len(SOURCES),gates_by_kind=dict(Counter(g['gate_kind'] for g in gates)),declared_case_cohorts=len(cases),profiles=len(profiles),source_edges=len(mapping),typed_prerequisite_edges=sum(len(json.loads(g['prerequisites_json'])) for g in gates),successful_observations=0,scope_obligations=[g['gate_id'] for g in gates if g['gate_kind']=='scope-resolution'],rejected_mutation_count=len(rejected)),indent=2))

if __name__=='__main__':main()
