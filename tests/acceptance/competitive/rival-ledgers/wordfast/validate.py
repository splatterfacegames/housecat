"""Validate Wordfast proposal structure and adversarial scope regressions, not parity."""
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
SIZES=[1000,100000,100001,1000000,10000000]
ROUTES=['desktop','CLI','MCP']
OS=['Windows','macOS','Linux']
KINDS={'implementation','metric','scope-resolution'}
FROZEN_BLOBS={'docs/competitive/requirements.csv':'f8f70dc52de2120b84c73c68feaac470807c091235c8b82b3c31c816884f04a4','docs/competitive/wordfast.md':'83e005d3abe684ab5caeec2ea94ea95f07cd69ab04a48d96d89580700f20fa09'}
def read(path):
    with path.open(encoding='utf-8-sig',newline='') as f:return list(csv.DictReader(f))

def check(gates,mapping,cases,profiles,lock):
    errors=[]
    def need(ok,msg):
        if not ok:errors.append(msg)
    for path,h in lock['files'].items():need(hashlib.sha256((ROOT/path).read_bytes()).hexdigest()==h,'immutable source changed '+path)
    need(lock.get('source_git_blob_sha256')==FROZEN_BLOBS,'pinned Git blob lock changed')
    for path,h in FROZEN_BLOBS.items():need(hashlib.sha256((ROOT/path).read_bytes().replace(b'\r\n',b'\n')).hexdigest()==h,'source differs from pinned Git blob '+path)
    need(set(lock['files'])=={'docs/competitive/requirements.csv','docs/competitive/wordfast.md'},'source lock files changed')
    inventory=read(ROOT/'docs/competitive/requirements.csv')
    source={r['requirement_id']:r for r in inventory if r['requirement_id'].startswith('wordfast-')}
    need(len(inventory)==lock['inventory_rows']==424,'inventory denominator changed')
    need(sorted(source)==lock['wordfast_inventory_ids'],'original source ID set changed')
    need(lock['execution_contract']['tm_sizes']==SIZES and lock['execution_contract']['adapters']==ROUTES and lock['execution_contract']['os']==OS,'locked scope changed')
    byid={g['gate_id']:g for g in gates};bycase={c['case_id']:c for c in cases};byp={p['applicability_id']:p for p in profiles}
    need(len(byid)==len(gates),'duplicate gate');need(len(bycase)==len(cases),'duplicate case');need(len(byp)==len(profiles),'duplicate profile')
    pilot=ROOT/'tests/acceptance/competitive/ledger-pilot'
    for rows,file in [(gates,'cafetran-gates.csv'),(cases,'cases.csv'),(mapping,'source-map.csv'),(profiles,'applicability.csv')]:
        expected=set(read(pilot/file)[0]);need(all(set(r)==expected for r in rows),'v2.1 column schema changed '+file)
    for g in gates:
        gid=g['gate_id']
        need(gid.startswith('WF-') and g['gate_kind'] in KINDS,gid+' identity/kind')
        need(g['relevance']=='required',gid+' silently excluded')
        need(g['current_result']=='unassessed' and g['dispatch_review']=='pending-L00-L15',gid+' unauthorized acceptance/dispatch')
        need(g['fixture_state']=='specified-not-materialized',gid+' invented fixture')
        need(not any(g[k] for k in ['artifact','tested_commit','reviewer']),gid+' invented observation')
        for k in ['fixture_setup','action','observable_oracle','match_criterion','exceed_criterion','aggregation_rule','contract_dependencies','external_blocker','rival_edition_entitlement']:
            need(bool(g[k].strip()),gid+' missing '+k)
        for k in ['fixture_setup','action','observable_oracle']:need(len(g[k])>=65,gid+' non-concrete '+k)
        need(g['primary_owner'] in {f'L{i:02d}' for i in range(1,15)},gid+' invalid owner')
        need(g['primary_owner'] not in g['support_owners'].split(';'),gid+' repeated owner')
        need(g['applicability_id'] in byp,gid+' unknown profile')
        need(any(c['gate_id']==gid for c in cases),gid+' no observation cohort')
        need(any(m['gate_id']==gid for m in mapping),gid+' no source')
        if g['gate_kind']=='metric':
            need(g['primary_owner']=='L01',gid+' metric owner')
            need('95%' in g['observable_oracle'] and any(x.isdigit() for x in g['observable_oracle']),gid+' numerical uncertainty missing')
            need(g['action']==lock['protocol_controls'].get(gid),gid+' preregistered workload controls changed')
            need(g['action'].startswith(lock.get('original_protocol_controls',{}).get(gid,'MISSING ORIGINAL CONTROL')),gid+' original protocol prefix removed')
        if g['gate_kind']=='implementation':need(bool(g['metric_gate_ids']),gid+' missing metric link')
        for m in filter(None,g['metric_gate_ids'].split(';')):need(m in byid and byid[m]['gate_kind']=='metric',gid+' invalid metric '+m)
        for d in g['gate_dependencies'].split(';'):need(d=='none' or d in byid,gid+' dangling prerequisite')
    need(len({g['action'] for g in gates})==len(gates),'generic repeated actions')
    # Native-format oracles intentionally share the preservation contract; fixture and
    # action supply each actual format and all field mappings. Other duplicates fail.
    nongeneric=[g for g in gates if not g['gate_id'].startswith('WF-D')]
    need(len({g['observable_oracle'] for g in nongeneric})==len(nongeneric),'repeated parent oracle')
    for m in mapping:
        need(m['gate_id'] in byid,'dangling map')
        need(m['relation'] in {'requirement','fixture','baseline-context','evidence-context','metric'},'invalid relation')
        need(bool(m['covered_clause']) and m['covered_clause'] in m['source_excerpt'],'non-verbatim covered clause')
        need(hashlib.sha256(m['source_excerpt'].encode()).hexdigest()==m['source_sha256'],'source edge hash')
        if m['source_kind']=='immutable-inventory':need(m['source_id'] in source and m['source_excerpt']==source[m['source_id']]['source wording'],'original source text changed')
        else:
            need(m['source_kind'] in ['report-context','plan-context'],'unknown contextual kind')
            path=ROOT/('docs/competitive/wordfast.md' if m['source_kind']=='report-context' else 'ATTACK_PLAN.md')
            need(m['source_excerpt'] in path.read_text(encoding='utf-8'),'context not found in source')
    need({m['source_id'] for m in mapping if m['source_kind']=='immutable-inventory'}==set(source),'missing original ID')
    for sid in source:
        if sid!='wordfast-scenario-5-5':need(any(m['source_id']==sid and m['relation']=='requirement' for m in mapping),sid+' requirement hidden as context')
    splits={'wordfast-scenario-1-1':['Q01','Q02'],'wordfast-scenario-1-3':['Q01','Q02'],'wordfast-scenario-1-6':['Q01','Q02','Q03','Q04'],'wordfast-scenario-2-3':['D02','D03'],'wordfast-scenario-2-4':['D01','D02','D03'],'wordfast-scenario-3-4':['P03'],'wordfast-scenario-3-5':['P05'],'wordfast-scenario-4-1':['R01','R02'],'wordfast-scenario-4-3':['E01','E02'],'wordfast-scenario-4-4':['R03'],'wordfast-scenario-5-3':['Q07','Q09']}
    for sid,ids in splits.items():need({'WF-'+g for g in ids}<={m['gate_id'] for m in mapping if m['source_id']==sid and m['relation']=='requirement'},sid+' conjunction lost')
    owners={'Q01':'L03','Q02':'L03','Q06':'L03','Q09':'L10','G03':'L11','G04':'L05','E01':'L09','E02':'L09','E03':'L09','E04':'L02','T03':'L04','P01':'L06','P02':'L06','P03':'L06','P05':'L04','R01':'L10','R02':'L10','R03':'L10','R04':'L11','O01':'L14','O02':'L13','O04':'L13','V01':'L12'}
    owners.update({f'D{i:02d}':'L07' for i in range(1,9)})
    for gid,owner in owners.items():need(byid.get('WF-'+gid,{}).get('primary_owner')==owner,gid+' wrong job owner')
    for gid in ['U01','U02','U03']:need(byid.get('WF-'+gid,{}).get('gate_kind')=='scope-resolution',gid+' unresolved scope erased')
    for pid in ['pro','server','classic','anywhere','local-mt','cloud-mt','format-PDF','format-GLP','format-SDLPPX','format-multilingual-package']:
        need(pid in byp,pid+' missing deployment/edition profile')
    need('centralized' in byp.get('anywhere',{}).get('deployment',''),'Anywhere relabeled local')
    need('separate' in byp.get('classic',{}).get('deployment',''),'Classic conflated with Pro')
    need('Windows' in byp.get('format-PDF',{}).get('deployment',''),'PDF Windows limitation lost')
    need('separate' in byp.get('server',{}).get('deployment',''),'Server conflated with Pro')
    need(byid.get('WF-O04',{}).get('gate_kind')=='implementation','Anywhere useful job erased')
    for c in cases:
        need(c['gate_id'] in byid and c['applicability_id'] in byp,'dangling case/profile')
        need(c['current_result']=='unassessed' and c['fixture_state']=='specified-not-materialized','invented case success/fixture')
        need(not any(c[k] for k in ['artifact','tested_commit','reviewer']),'invented case evidence')
        if c['corpus_size']:
            try:
                n=int(c['corpus_size']);need(n in SIZES and c['late_id']==f'C{n-1:06d}' and c['last_id']==f'C{n:06d}' and c['expected_cardinality']==str(n),c['case_id']+' wrong N binding')
            except ValueError:errors.append('invalid size')
        if c['source_case_id']:
            original=bycase.get(c['source_case_id']);need(original is not None and original['gate_id']==c['source_gate_id'],'bad source observation')
            if original:
                for k in ['corpus_size','late_id','last_id','expected_cardinality','adapter','os','applicability_id','edit_variation']:
                    need(c[k]==original[k],c['case_id']+' source dimension drift '+k)

    def matrix(gid,fields,expected):
        actual=Counter(tuple(c[k] for k in fields) for c in cases if c['gate_id']=='WF-'+gid)
        need(actual==Counter(expected),gid+' matrix incomplete/replaced')
    for gid in ['Q01','Q02','Q03']:matrix(gid,['adapter','variation_setup'],itertools.product(ROUTES,['segment','project']))
    matrix('Q04',['adapter','variation_setup'],((r,f'{s} / {flag} / source={src} / target=犬') for r,s,flag,src in itertools.product(ROUTES,['segment','project'],['case-sensitive','case-insensitive'],['cat','Cat','CAT','concatenate'])))
    matrix('Q05',['adapter','variation_setup'],itertools.product(ROUTES,['tags','placeholders','numbers','punctuation','length']))
    matrix('Q09',['adapter','variation_setup'],itertools.product(ROUTES,['HTML','CSV','JSON']))
    matrix('G04',['adapter','variation_setup','expected_cardinality'],((r,f'{fmt} / concepts={n}',str(n)) for r,fmt,n in itertools.product(ROUTES,['TBX dialect unresolved','TSV UTF-8'],[1000,10000,100000])))
    input_vectors=[('Japanese IME / popup open','日本語','',''),('Japanese IME / popup closed','日本語','',''),('RTL Arabic selection delete','A 42Z','1','11'),('RTL digits selection replace','Aمرحبا 24Z','12','14'),('combining grapheme backspace','AZ','1','4'),('ZWJ grapheme backspace','AZ','1','12')]
    actual=Counter((c['os'],c['variation_setup'] if c['variation_setup'].startswith('Japanese IME') else c['variation_setup'].split(' / ')[0],c['expected_target'],c['replacement_start_utf8'],c['replacement_end_utf8']) for c in cases if c['gate_id']=='WF-E08')
    need(actual==Counter((os,*v) for os,v in itertools.product(OS,input_vectors)),'E08 complete native input vector matrix changed')
    for c in cases:
        if c['gate_id']=='WF-E08' and not c['variation_setup'].startswith('Japanese IME'):
            need('Undo restores' in c['variation_setup'] and 'Caret becomes1' in c['variation_setup'] or c['gate_id']=='WF-E08' and 'Undo restores' in c['variation_setup'] and ('caret becomes1' in c['variation_setup'] or 'caret becomes14' in c['variation_setup']), 'E08 exact post-edit/undo caret missing')
    for gid in ['T01','T02','T03']:matrix(gid,['corpus_size','adapter'],itertools.product(map(str,SIZES),ROUTES))
    matrix('T04',['adapter','variation_setup'],((r,f'{p} / {d}') for r,p,d in itertools.product(ROUTES+['shared service'],['master-restricted','client-restricted','project-allowed'],['absent','existing SENTINEL'])))
    for i in range(1,9):
        matrix(f'D{i:02d}',['edit_variation','variation_setup'],itertools.product(['no-op','translated-all','unsupported-preflight'],['selectable-text','scanned-raster'] if i==8 else ['native']))
    for gid in ['P02','P03']:matrix(gid,['edit_variation'],[(x,) for x in ['no-op','single-edit','translated-all']])
    matrix('P04',['variation_setup','expected_target'],[('target-language=ja','<g id="1">弁を開く</g><x id="2"/>'),('target-language=fr','<g id="1">Ouvrir la vanne</g><x id="2"/>')])
    matrix('P05',['variation_setup','adapter'],((f'{fmt} / {request} / {dest}',r) for fmt,r,request,dest in itertools.product(['GLP','SDLPPX','multilingual-package'],ROUTES,['allowed T/G','denied T/G/master-M'],['absent','existing SENTINEL'])))
    matrix('R03',['variation_setup'],[('retain translator',),('accept reviewer',)])
    matrix('U03',['applicability_id'],[('classic',),('anywhere',)])
    for mid in ['task-time','file-correctness','interoperability','resource-fidelity','installation','automation']:
        g=byid.get('WF-M-'+mid,{})
        deps=g.get('gate_dependencies','').split(';')
        expected=Counter(c['case_id'] for c in cases if c['gate_id'] in deps)
        actual=Counter(c['source_case_id'] for c in cases if c['gate_id']=='WF-M-'+mid)
        need(actual==expected,mid+' source timing/fidelity observations incomplete')
    matrix('M-retrieval',['corpus_size','cache_mode'],itertools.product(map(str,SIZES),['cold','warm']))
    matrix('M-latency',['corpus_size','cache_mode'],list(itertools.product(map(str,SIZES),['cold','warm']))+[('','')])
    matrix('M-resources',['corpus_size','segment_count'],itertools.product(map(str,SIZES),['1000','10000','100000']))
    for mid,langs in [('terminology',['en→ja','en→fr','en→ar']),('qa',['en','ja','ar'])]:matrix('M-'+mid,['variation_setup','measurement'],itertools.product(langs,['quality','operator-correction-time']))
    matrix('M-cost',['cost_stratum','applicability_id'],[('desktop-only','pro'),('LAN-TM','server'),('local-MT','local-mt'),('consented-cloud-MT','cloud-mt'),('on-prem-browser','anywhere')])
    matrix('M-accessibility',['os','variation_setup'],((os,f'{s}% / {t} / {w} / {a}') for os,s,t,w,a in itertools.product(OS,[100,150,200],['light','dark'],['1024x768','dual1920x1080'],['keyboard','native-screen-reader'])))
    for token,gid,field in [('300ms','Q06','fixture_setup'),('a"+20×"あ','Q10','fixture_setup'),('Merely opening extracted XLIFF','P02','observable_oracle'),('Unsupported conversion cannot pass preservation until resolved','T03','observable_oracle'),('100000-source-word','M-cost','action'),('36 months','M-cost','action'),('Two independent reviewers','M-qa','action'),('Two linguists','M-terminology','action')]:need(token in byid.get('WF-'+gid,{}).get(field,''),gid+' lost concrete oracle/control '+token)
    correction_controls={
      'WF-P05':{'fixture_setup':['NO export, package-inclusion','resource_ids=[T,G,master-M]','SENTINEL (8 bytes)'],'action':['crafted resource_ids=[T,G,master-M]','as translator-P'],'observable_oracle':['permission-denied identifying master-M','unchanged directory listing','identical SHA256','no temp/partial artifacts','M hash unchanged']},
      'WF-P04':{'fixture_setup':['full fr target=<g id="1">Ancienne vanne</g><x id="2"/>'],'observable_oracle':['<g id="1">Ouvrir la vanne</g><x id="2"/>','both b/A full tagged targets remain exactly at initial values']},
      'WF-E08':{'fixture_setup':['Aمرحبا 42Z','AéZ','A👩‍💻Z'],'action':['never DOM/programmatic selection','Ctrl+Z on Windows/Linux or Cmd+Z on macOS'],'observable_oracle':['undo restores original bytes and stated caret/selection','including decomposed accent and ZWJ']},
      'WF-M-recovery':{'action':['process-kill at controller-confirmed process exit','disk-full at first failed write receipt with injected ENOSPC','delayed-response at the controller timestamp','disconnect at controller-confirmed transport loss','Stop only after independent receipt/DB/artifact comparison','RECOVERY-PROBE from before to after','Timeout at600 seconds','unsuccessful rival recovery leaves the paired comparative speed claim unresolved'],'exceed_criterion':['Only complete successful paired recoveries']}}
    for gid in ['WF-M-terminology','WF-M-qa']:
        correction_controls[gid]={'action':['It stops only when an independent blinded adjudicator accepts the persisted final correction','explicitly accepts an unchanged clean negative','rejected corrections continue on the same clock','Fixed600-second per-unit timeout','Corpus totals include every clean negative and failed unit'],'match_criterion':['residual errors and introduced errors each must be no worse than rival','no introduced critical error'],'exceed_criterion':['residual errors and introduced errors each must be no worse than rival','same independently accepted final-correction/clean-negative timing and all error guards apply at the zero-FP ceiling']}
    for gid,fields in correction_controls.items():
        for field,tokens in fields.items():
            for token in tokens:need(token in byid.get(gid,{}).get(field,''),gid+' missing independent-review control: '+token)
    need('20%' not in byid.get('WF-M-interoperability',{}).get('match_criterion',''),'match incorrectly requires timing gain')
    graph={};edges_by={}
    for g in gates:
        gid=g['gate_id']
        try:edges=json.loads(g['prerequisites_json'])
        except ValueError:errors.append(gid+' malformed prerequisites');edges=[]
        if not isinstance(edges,list):errors.append('prerequisites not list');edges=[]
        valid=[]
        for e in edges:
            if not isinstance(e,dict) or set(e)!={'for_state','branch','gate_id','required_state','case_ids'}:errors.append(gid+' untyped edge');continue
            need(e['for_state'] in ['matched','exceeded'] and e['required_state'] in ['matched','exceeded'],'invalid state')
            need(e['branch'] in ['always','ceiling'] and (e['branch']=='always' or e['for_state']=='exceeded'),'invalid branch')
            need(e['gate_id'] in byid,'dangling typed gate')
            ids=e['case_ids']
            if not isinstance(ids,list) or not ids or not all(isinstance(x,str) for x in ids):errors.append('typed evidence cases required');continue
            need(len(set(ids))==len(ids) and all(x in bycase and bycase[x]['gate_id']==e['gate_id'] for x in ids),'invalid typed evidence subset')
            graph.setdefault((gid,e['for_state']),set()).add((e['gate_id'],e['required_state']));valid.append(e)
        edges_by[gid]=valid
    def has(gid,target,req='matched',state='matched',branch='always',ids=None):
        wanted=set(ids if ids is not None else [c['case_id'] for c in cases if c['gate_id']==target])
        return any(e['gate_id']==target and e['required_state']==req and e['for_state']==state and e['branch']==branch and set(e['case_ids'])==wanted for e in edges_by.get(gid,[]))
    for g in gates:
        for d in g['gate_dependencies'].split(';'):
            if d!='none':need(has(g['gate_id'],d),g['gate_id']+' implementation dependency lacks full typed evidence '+d)
        if g['gate_kind']=='metric':need(has(g['gate_id'],g['gate_id'],state='exceeded'),g['gate_id']+' exceed bypasses own matched state')
    for g,t,r,s,b in [('interoperability','file-correctness','matched','matched','always'),('file-correctness','interoperability','exceeded','exceeded','always'),('resources','retrieval','matched','matched','always'),('resources','latency','matched','matched','always'),('latency','retrieval','matched','matched','always'),('privacy','installation','matched','exceeded','always')]:need(has('WF-M-'+g,'WF-M-'+t,r,s,b),g+' state prerequisite weakened/missing')
    for mid,sources,branch in [('resource-fidelity',['WF-G04','WF-T03'],'always'),('retrieval',['WF-T02'],'ceiling')]:
        subset=[c['case_id'] for c in cases if c['gate_id']=='WF-M-task-time' and c['source_gate_id'] in sources]
        need(bool(subset) and has('WF-M-'+mid,'WF-M-task-time','exceeded','exceeded',branch,subset),mid+' wrong timed evidence subset')
    done=set()
    def visit(node,active):
        if node in active:errors.append('typed state cycle');return
        if node in done:return
        for dep in graph.get(node,set()):visit(dep,active|{node})
        done.add(node)
    for node in graph:visit(node,set())
    return errors

def main():
    parser=argparse.ArgumentParser();parser.add_argument('--self-test',action='store_true');args=parser.parse_args()
    data=[read(HERE/'gates.csv'),read(HERE/'source-map.csv'),read(HERE/'cases.csv'),read(HERE/'applicability.csv'),json.loads((HERE/'source-lock.json').read_text(encoding='utf-8'))]
    errors=check(*data)
    if errors:raise SystemExit('\n'.join(errors))
    mutations=[]
    if args.self_test:
        def reject(label,mutate):
            changed=copy.deepcopy(data);mutate(changed)
            if not check(*changed):raise SystemExit('accepted invalid mutation: '+label)
            mutations.append(label)
        def g(x,gid):return next(g for g in x[0] if g['gate_id']=='WF-'+gid)
        reject('lost source ID',lambda x:x[1].__setitem__(slice(None),[m for m in x[1] if m['source_id']!='wordfast-scenario-1-5']))
        reject('changed frozen source lock',lambda x:x[4]['files'].__setitem__('docs/competitive/wordfast.md','0'*64))
        reject('hidden scenario job',lambda x:[m.update(relation='evidence-context') for m in x[1] if m['source_id']=='wordfast-scenario-4-3'])
        reject('wrong DOCX owner',lambda x:g(x,'D01').update(primary_owner='L06'))
        reject('invented match',lambda x:g(x,'P02').update(current_result='matched'))
        reject('invented fixture',lambda x:x[2][0].update(fixture_state='materialized'))
        reject('removed metric linkage',lambda x:g(x,'E01').update(metric_gate_ids=''))
        reject('erased Anywhere user job',lambda x:g(x,'O04').update(gate_kind='scope-resolution'))
        reject('erased Classic scope',lambda x:g(x,'U03').update(gate_kind='implementation'))
        reject('Anywhere relabeled local',lambda x:next(p for p in x[3] if p['applicability_id']=='anywhere').update(deployment='local'))
        reject('PDF platform broadened',lambda x:next(p for p in x[3] if p['applicability_id']=='format-PDF').update(deployment='all platforms'))
        # Every concrete source conjunction matrix cell is independently removed.
        matrix_gates={'WF-'+g for g in ['Q01','Q02','Q03','Q04','Q05','Q09','G04','E08','T01','T02','T03','D01','D02','D03','D04','D05','D06','D07','D08','P02','P03','P04','P05','R03','U03']}
        for c in data[2]:
            if c['gate_id'] in matrix_gates:
                cid=c['case_id'];reject('missing '+cid,lambda x,cid=cid:x[2].__setitem__(slice(None),[c for c in x[2] if c['case_id']!=cid]))
        perm=[c for c in data[2] if c['gate_id']=='WF-T04']
        for i,c in enumerate(perm):
            other=perm[(i+1)%len(perm)];cid=c['case_id']
            reject('replaced permission '+cid,lambda x,cid=cid,o=other:next(c for c in x[2] if c['case_id']==cid).update(adapter=o['adapter'],variation_setup=o['variation_setup']))
        reject('lost desktop cost',lambda x:x[2].__setitem__(slice(None),[c for c in x[2] if c['cost_stratum']!='desktop-only']))
        reject('wrong N late ID',lambda x:next(c for c in x[2] if c['gate_id']=='WF-T03' and c['corpus_size']=='1000').update(last_id='C100001'))
        reject('lost export timing',lambda x:x[2].__setitem__(slice(None),[c for c in x[2] if not(c['gate_id']=='WF-M-task-time' and c['source_gate_id']=='WF-T03' and c['corpus_size']=='100001')]))
        reject('lost gold controls',lambda x:g(x,'M-qa').update(action='Measure spelling on examples.'))
        reject('lost cost controls',lambda x:g(x,'M-cost').update(action='Compare license prices.'))
        reject('match requires improvement',lambda x:g(x,'M-interoperability').update(match_criterion='20% faster required.'))
        def edgechange(x,consumer,target,fn):
            row=g(x,'M-'+consumer);es=json.loads(row['prerequisites_json']);e=next(e for e in es if e['gate_id']=='WF-M-'+target);fn(es,e);row['prerequisites_json']=json.dumps(es)
        reject('missing typed edge',lambda x:edgechange(x,'file-correctness','interoperability',lambda es,e:es.remove(e)))
        reject('untyped state',lambda x:edgechange(x,'file-correctness','interoperability',lambda es,e:e.pop('required_state')))
        reject('invalid state',lambda x:edgechange(x,'file-correctness','interoperability',lambda es,e:e.update(required_state='partial')))
        reject('weakened timed prerequisite',lambda x:edgechange(x,'file-correctness','interoperability',lambda es,e:e.update(required_state='matched')))
        reject('actual state cycle',lambda x:edgechange(x,'interoperability','file-correctness',lambda es,e:e.update(required_state='exceeded')))
        reject('wrong resource time subset',lambda x:edgechange(x,'resource-fidelity','task-time',lambda es,e:e.update(case_ids=[next(c['case_id'] for c in x[2] if c['gate_id']=='WF-M-task-time' and c['source_gate_id']=='WF-G03')])) )
        for gid,field,token in [('P05','fixture_setup','NO export, package-inclusion'),('P05','action','crafted resource_ids=[T,G,master-M]'),('P05','observable_oracle','identical SHA256'),('P04','fixture_setup','Ancienne vanne'),('E08','observable_oracle','undo restores original bytes and stated caret/selection'),('M-terminology','exceed_criterion','residual errors and introduced errors each must be no worse than rival'),('M-qa','exceed_criterion','residual errors and introduced errors each must be no worse than rival'),('M-recovery','action','RECOVERY-PROBE from before to after'),('M-recovery','action','unsuccessful rival recovery leaves the paired comparative speed claim unresolved')]:
            reject('removed review control '+gid+' '+token,lambda x,gid=gid,field=field,token=token:g(x,gid).update({field:g(x,gid)[field].replace(token,'REMOVED')}))
        for gid in ['M-terminology','M-qa']:
            def remove_stop(x,gid=gid):
                row=g(x,gid);row['action']=row['action'].replace('It stops only when an independent blinded adjudicator accepts the persisted final correction','Stop at first save')
                x[4]['protocol_controls'][row['gate_id']]=row['action']
            reject('weakened adjudication stop despite amended lock '+gid,remove_stop)
        reject('wrong French full target',lambda x:next(c for c in x[2] if c['gate_id']=='WF-P04' and c['variation_setup']=='target-language=fr').update(expected_target='Ouvrir la vanne'))
        reject('wrong ZWJ byte range',lambda x:next(c for c in x[2] if c['gate_id']=='WF-E08' and c['variation_setup'].startswith('ZWJ')).update(replacement_end_utf8='5'))
    print(json.dumps(dict(validation='PASS: structural proposal only; independent semantics/dispatch and runtime acceptance pending',original_inventory_rows=424,original_wordfast_ids=len(data[4]['wordfast_inventory_ids']),gates_by_kind=dict(Counter(g['gate_kind'] for g in data[0])),cases=len(data[2]),profiles=len(data[3]),source_edges=len(data[1]),typed_edges=sum(len(json.loads(g['prerequisites_json'])) for g in data[0]),scope_obligations=[g['gate_id'] for g in data[0] if g['gate_kind']=='scope-resolution'],successful_observations=0,rejected_mutations=len(mutations),mutation_labels=mutations),ensure_ascii=False,indent=2))
if __name__=='__main__':main()
