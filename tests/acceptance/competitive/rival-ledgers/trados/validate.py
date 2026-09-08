"""Validate the Trados proposal's structure and required semantics, never product success."""
from __future__ import annotations
import argparse
import copy
import csv
import hashlib
import itertools
import json
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[4]
SIZES = ['1000', '100000', '100001', '1000000', '10000000']
ROUTES = ['desktop', 'CLI', 'MCP']
OSES = ['Windows', 'macOS', 'Linux']
COST = {'desktop-only':'studio','GroupShare-team':'groupshare','local-MT':'local-ai','consented-cloud-MT':'cloud-mt','Team-cloud':'cloud-team','Accelerate-cloud':'cloud-accelerate','Enterprise-cloud':'cloud-enterprise'}

def read(name):
    with (HERE/name).open(encoding='utf-8', newline='') as f:
        return list(csv.DictReader(f))

def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()

def check(gates, cases, profiles, mapping, lock):
    errors=[]
    def require(test, message):
        if not test: errors.append(message)
    def matrix(gid, actual, expected):
        require(Counter(actual)==Counter(expected), gid+' required tuple product changed')
    by_id={g['gate_id']:g for g in gates}
    by_case={c['case_id']:c for c in cases}
    pids={p['applicability_id'] for p in profiles}
    def gc(gid): return [c for c in cases if c['gate_id']=='TR-'+gid]
    def js(c):
        try:
            obj=json.loads(c['variation_setup'])
            if not isinstance(obj,dict): raise ValueError()
            return obj
        except (ValueError,TypeError):
            errors.append(c['case_id']+' invalid tuple JSON'); return {}
    def get(gid): return by_id.get('TR-'+gid,{})
    require(len(by_id)==len(gates),'duplicate gate')
    require(len(by_case)==len(cases),'duplicate case')
    require(len(pids)==len(profiles),'duplicate profile')
    for path,h in lock.get('files',{}).items():
        require(hashlib.sha256((ROOT/path).read_bytes()).hexdigest()==h,'immutable source changed '+path)
    require(set(lock.get('files',{}))=={'docs/competitive/trados.md','docs/competitive/requirements.csv','ATTACK_PLAN.md','MATCH_PLAN.md'},'missing source file lock')
    # Anchors are the immutable base blobs, independent of a mutable local lock.
    require(lock['files'].get('docs/competitive/requirements.csv')=='6b2e5cdf58a1eddc4bdf1c2f04924f7b664878f597c777ebb38c81d6bfbb4984','inventory base hash changed')
    require(lock['files'].get('docs/competitive/trados.md')=='e34fbf2dd487679796a5507fa098a99d2ec51cb141fcc374e42a14b32e4a7108','Trados report base hash changed')
    with (ROOT/'docs/competitive/requirements.csv').open(encoding='utf-8-sig',newline='') as f: inventory=list(csv.DictReader(f))
    source={r['requirement_id']:r for r in inventory if r['requirement_id'].startswith('trados-')}
    expected_ids={f'trados-cap-{i}' for i in range(1,12)} | {f'trados-scenario-{i}-{j}' for i,total in [(1,4),(2,5),(3,5),(4,4),(5,4)] for j in range(1,total+1)}
    require(len(inventory)==lock['inventory_rows']==424,'inventory denominator changed')
    require(set(source)==set(lock['trados_inventory_ids'])==expected_ids,'original Trados ID set changed')
    require({m['source_id'] for m in mapping if m['source_kind']=='immutable-inventory'}==expected_ids,'original source coverage missing/extra')
    report=(ROOT/'docs/competitive/trados.md').read_text(encoding='utf-8')
    plan=(ROOT/'ATTACK_PLAN.md').read_text(encoding='utf-8')
    for m in mapping:
        require(m['gate_id'] in by_id,'dangling source gate')
        require(m['source_kind'] in {'immutable-inventory','report-context','plan-context'},'invalid source kind')
        require(m['relation'] in {'requirement','fixture','baseline-context','evidence-context','metric'},'invalid source relation')
        require(bool(m['covered_clause']) and m['covered_clause'] in m['source_excerpt'],'clause not exact substring')
        require(digest(m['source_excerpt'])==m['source_sha256'],'source excerpt hash mismatch')
        if m['source_kind']=='immutable-inventory':
            require(m['source_id'] in source and m['source_excerpt']==source.get(m['source_id'],{}).get('source wording'),'source text changed')
        else:
            require(m['source_excerpt'] in (plan if m['source_kind']=='plan-context' else report),'context excerpt not in frozen source')
    for g in gates:
        gid=g['gate_id']
        require(gid.startswith('TR-'),'wrong rival prefix')
        require(g['gate_kind'] in {'implementation','metric','scope-resolution'},gid+' invalid kind')
        require(g['relevance']=='required',gid+' excluded scope')
        require(g['current_result']=='unassessed' and g['dispatch_review']=='pending-L00-L15',gid+' unauthorized acceptance/dispatch')
        require(g['fixture_state']=='specified-not-materialized',gid+' invented materialization')
        require(not any(g[k] for k in ['artifact','tested_commit','reviewer']),gid+' invented runtime evidence')
        require(g['applicability_id'] in pids,gid+' bad profile')
        require(g['primary_owner'] in {f'L{i:02}' for i in range(1,15)},gid+' owner invalid')
        require(g['primary_owner'] not in g['support_owners'].split(';'),gid+' repeated owner')
        for field in ['user_job','fixture_setup','action','observable_oracle','match_criterion','exceed_criterion','aggregation_rule','contract_dependencies','rival_edition_entitlement','external_blocker']:
            require(len(g[field].strip())>=12,gid+' nonconcrete '+field)
        require(any(c['gate_id']==gid for c in cases),gid+' missing observations')
        require(any(m['gate_id']==gid for m in mapping),gid+' missing provenance')
        if g['gate_kind']=='implementation': require(bool(g['metric_gate_ids']),gid+' missing metric')
        for mid in filter(None,g['metric_gate_ids'].split(';')): require(mid in by_id and by_id[mid]['gate_kind']=='metric',gid+' wrong metric link')
        if g['gate_kind']=='metric':
            require(g['primary_owner']=='L01',gid+' measurement owner')
            require('95%' in g['exceed_criterion'] and any(ch.isdigit() for ch in g['observable_oracle']),gid+' missing numeric/statistical rule')
            require(g['observable_oracle']=='MATCH: '+g['match_criterion']+' EXCEED: '+g['exceed_criterion'],gid+' state predicate divergence')
            require(digest(g['action']+'\n'+g['match_criterion']+'\n'+g['exceed_criterion'])==lock['metric_protocol_sha256'].get(gid),gid+' preregistered workload/threshold changed')
    require(len({g['action'] for g in gates})==len(gates),'generic repeated action')
    require(len({g['observable_oracle'] for g in gates})==len(gates),'generic repeated parent oracle')
    for c in cases:
        require(c['gate_id'] in by_id and c['applicability_id'] in pids,c['case_id']+' missing gate/profile')
        require(c['current_result']=='unassessed' and c['fixture_state']=='specified-not-materialized',c['case_id']+' unsupported case state')
        require(not any(c[k] for k in ['artifact','tested_commit','reviewer']),c['case_id']+' invented evidence')
        js(c)
        if c['corpus_size']:
            require(c['corpus_size'] in SIZES,c['case_id']+' unregistered TM size')
            try:
                n=int(c['corpus_size']); require((c['late_id'],c['last_id'],c['expected_cardinality'])==(f'TRU{n-1:08}',f'TRU{n:08}',str(n)),c['case_id']+' invalid N-bound identity/cardinality')
            except ValueError: errors.append(c['case_id']+' invalid integer')
        if c['source_case_id']:
            origin=by_case.get(c['source_case_id'],{})
            require(c['source_gate_id']==origin.get('gate_id'),c['case_id']+' missing source observation')
            for field in ['variation_setup','os','applicability_id','corpus_size','late_id','last_id','expected_cardinality','adapter','segment_count','edit_variation','expected_target']:
                require(c[field]==origin.get(field),c['case_id']+' source dimension drift '+field)

    # These expected products are independently declared here, never read from
    # source-lock expected IDs/counts. Duplicating a tuple cannot replace a cell.
    require(lock['execution_contract']['tm_sizes']==list(map(int,SIZES)),'TM workload scope changed')
    require(lock['execution_contract']['adapters']==ROUTES and lock['execution_contract']['oses']==OSES,'adapter/OS scope changed')
    matrix('T04',((c['corpus_size'],c['adapter']) for c in gc('T04')),itertools.product(SIZES,ROUTES))
    for gid in ['P06','T01']: matrix(gid,(c['corpus_size'] for c in gc(gid)),SIZES)
    matrix('A03',((c['corpus_size'],js(c).get('voice')) for c in gc('A03')),itertools.product(SIZES,['formal-early','casual-late','voice-disabled','missing-scope']))
    matrix('T06',(js(c).get('policy') for c in gc('T06')),['writable-project','no-write-TM','read-only-TM','blocking-QA'])
    matrix('D01',(c['edit_variation'] for c in gc('D01')),['no-op','translated-output'])
    for gid in ['P02','P03']: matrix(gid,(c['edit_variation'] for c in gc(gid)),['no-op','single-edit'])
    matrix('P04',((js(c).get('return_route'),c['edit_variation']) for c in gc('P04')),itertools.product(['SDLXLIFF','SDLRPX'],['no-op','single-edit']))
    matrix('R01',(c['adapter'] for c in gc('R01')),ROUTES)
    matrix('R02',(js(c).get('review_route') for c in gc('R02')),['external-reviewer','inside-Studio'])
    matrix('R04',(js(c).get('choice') for c in gc('R04')),['retain-local','accept-reviewer'])
    matrix('T05',((js(c).get('resource'),c['adapter'],js(c).get('destination')) for c in gc('T05')),itertools.product(['master-restricted','client-restricted','project-allowed'],ROUTES+['shared-service'],['absent','existing-sentinel']))
    matrix('G02',((js(c).get('dialect'),c['adapter']) for c in gc('G02')),itertools.product(['TBX-v2','TBX-v3'],ROUTES))
    matrix('Q01',((js(c).get('mode'),c['adapter'],js(c).get('rules')) for c in gc('Q01')),itertools.product(['segment','batch'],ROUTES,['both-enabled','missing-disabled','forbidden-disabled','both-disabled']))
    require(all(js(c).get('units')=='Q1,Q2,Q3,Q4,Q5,Q6,Q7,Q8' for c in gc('Q01')),'QA gold rows missing')
    matrix('Q02',(js(c).get('mode') for c in gc('Q02')),['segment','batch'])
    matrix('Q03',((js(c).get('mode'),c['adapter'],js(c).get('rules')) for c in gc('Q03')),itertools.product(['segment','batch'],ROUTES,['enabled','disabled']))
    matrix('E03',((c['os'],js(c).get('popup'),js(c).get('key')) for c in gc('E03')),itertools.product(OSES,['open','closed'],['Enter']))
    require(all(c['expected_target']=='日本語' for c in gc('E03')),'IME target changed')
    matrix('E04',((c['os'],js(c).get('display'),js(c).get('scale'),js(c).get('theme'),js(c).get('assistive')) for c in gc('E04')),itertools.product(OSES,['1024x768','1920x1080-dual'],[100,150,200],['light','dark','high-contrast'],['keyboard','native-screen-reader']))
    matrix('E05',(c['segment_count'] for c in gc('E05')),['1000','10000','100000'])
    matrix('O03',((js(c).get('first'),js(c).get('stale')) for c in gc('O03')),itertools.permutations(ROUTES,2))
    matrix('S02',((js(c).get('role'),js(c).get('action'),c['adapter']) for c in gc('S02')),itertools.product(['admin','translator','reviewer','nonmember'],['read-project','write-assigned','approve-review','export-resource'],ROUTES+['direct-service']))
    for c in gc('S02'):
        v=js(c); role,act=v.get('role'),v.get('action')
        allowed=role=='admin' or (role=='translator' and act in ['read-project','write-assigned']) or (role=='reviewer' and act in ['read-project','approve-review'])
        require(v.get('expected')==('allowed' if allowed else 'denied') and v.get('resource_export_policy')=='admin-only','server authority oracle changed')
    matrix('X01',(c['applicability_id'] for c in gc('X01')),['cloud-team','cloud-accelerate','cloud-enterprise'])
    for gid in ['D02','X01']: require(get(gid).get('gate_kind')=='scope-resolution',gid+' unresolved scope removed')
    matrix('A01',((js(c).get('endpoint'),js(c).get('mode')) for c in gc('A01')),itertools.product(['loopback','LAN'],['success','timeout','HTTP503','cancel','late-human-edit']))
    matrix('A02',(js(c).get('mode') for c in gc('A02')),['success','timeout','HTTP503','cancel','late-human-edit'])
    for mid in ['task-time','file-correctness','interoperability','resource-fidelity','review-time','privacy','accessibility']:
        deps=get('M-'+mid).get('gate_dependencies','').split(';')
        matrix('M-'+mid,(c['source_case_id'] for c in gc('M-'+mid)),(c['case_id'] for c in cases if c['gate_id'] in deps))
    for mid in ['retrieval','latency']:
        matrix('M-'+mid,((c['corpus_size'],c['cache_mode']) for c in gc('M-'+mid) if c['corpus_size']),itertools.product(SIZES,['cold','warm']))
    matrix('M-resources',((c['corpus_size'],c['segment_count']) for c in gc('M-resources')),itertools.product(SIZES,['1000','10000','100000']))
    matrix('M-terminology',((js(c).get('language'),js(c).get('concepts'),c['measurement']) for c in gc('M-terminology')),itertools.product(['en','ja','fr'],[10000,100000],['quality','operator-correction-time']))
    matrix('M-qa',((js(c).get('language'),c['measurement']) for c in gc('M-qa')),itertools.product(['English','Japanese','RTL','combining'],['quality','operator-correction-time']))
    matrix('M-recovery',((js(c).get('workflow'),js(c).get('fault')) for c in gc('M-recovery')),itertools.product(['TR-'+g for g in ['R03','R04','T06','O02','O03','S02']],['process-crash','disk-full','disconnect']))
    require(all(js(c).get('cycles')==1000 and js(c).get('timed-repeats')==30 for c in gc('M-recovery')),'fault workload reduced')
    matrix('M-team',((js(c).get('users'),js(c).get('schedule')) for c in gc('M-team')),itertools.product([2,5,25],['unauthorized','stale','disconnect']))
    matrix('M-installation',((c['os'],js(c).get('path')) for c in gc('M-installation')),itertools.product(OSES,['clean-install','upgrade','interrupted-upgrade','backup-restore']))
    matrix('M-linguistic',((js(c).get('language_pair'),c['applicability_id']) for c in gc('M-linguistic')),itertools.product(['en→ja','ja→en'],['local-ai','cloud-mt']))
    require(lock['execution_contract']['cost_strata']==COST,'cost scope lock changed')
    matrix('M-cost',((c['cost_stratum'],c['applicability_id']) for c in gc('M-cost')),COST.items())

    # Semantic guardrails specifically tied to Trados source traps.
    guards={
      'D01':['footnotes','embedded image/OLE','No repair prompt'],
      'D02':['more than 50 file types','each advertised import/export'],
      'P01':['A1/A2 as distinct segments within U1','SDL extensions','rejected'],
      'P02':['skeletons','unknown SDL','no-op','single-edit'],
      'P03':['successfully reconciles','P-TR/file IDs','ZIP'],
      'P04':['Both native target documents generate','SDLXLIFF reopen alone'],
      'P06':['TMX success never certifies SDLTM','N identities'],
      'R03':['R1=新一,R2=新二','R3 rejected','C1 on R4 authored Bob','R5=現地五','R6 approval'],
      'R04':['base旧二/local競合二/reviewer新二','No silent overwrite','replay'],
      'R05':['all four stages','stale restore'],
      'T02':['old document/unit/revision','changed D3','context score'],
      'T04':['N=100001','TRU00100000','TRU00100001','cannot pass declared preservation until resolved'],
      'T05':['existing sentinel byte-identical','no temp artifact'],
      'G01':['French vanne','A reference','definition/example/subject'],
      'Q01':['Q1(V),Q8(A)','Q2(V)','Q3/Q4/Q6','Q5/Q7','Disabled rule'],
      'S04':['GroupShare','standalone Studio','LAN'],
      'X01':['All three named cloud categories','hybrid preview/AI','No inferred offline parity'],
    }
    for gid,words in guards.items():
        text=get(gid).get('observable_oracle','')
        for word in words: require(word in text,gid+' missing source control '+word)
    # These counterexamples are pinned independently of mutable protocol hashes.
    for gid in ['T01','T04','M-retrieval','M-latency','M-resource-fidelity','M-resources']:
        fixture=get(gid).get('fixture_setup','')
        for word in ['Replace exactly four existing entries within N, never append','TRU(N-3) source=Close door','TRU(N-2) source=Ready now?','late_id=TRU(N-1)','last_id=TRU(N)']:
            require(word in fixture,gid+' missing within-N candidate '+word)
    for word in ['Two mandatory sequential phases','full-N phase only, never the four-entry diagnostic','T1=TRU(N-1), T2=TRU(N), T3=TRU(N-2), T4=TRU(N-3)','neither phase substitutes for the other']:
        require(word in get('T01').get('fixture_setup',''),'T01 missing phase/cardinality binding '+word)
    for gid in ['M-task-time','M-review-time','M-team']:
        action=get(gid).get('action','')
        for word in ['3 reset repeats per exact case','per-operator median of3','Tail-statistic procedure overrides median aggregation only for p95','30 separately reset paired raw tail durations','Never reduce tail trials to operator medians','ceil(0.95*360)=342','Bootstrap12 paired operator clusters','all30 raw paired trials','Recompute both product p95 values and their ratio','ceil(0.95*30*n)','Failed or unrecovered trials block acceptance']:
            require(word in action,gid+' missing exact tail/median control '+word)
        require('operator-median aggregation applies only to median measures' in get(gid).get('aggregation_rule',''),gid+' ambiguous median/tail aggregation')
    endpoint_guards={
      'M-task-time':['first workflow command','independent complete source oracle','active seconds and end-to-end seconds separately','Both task-p95 ratios must be<=1 and their upper95% bounds<=1','every block<=50ms'],
      'M-review-time':['R04 retain-local and accept-reviewer','R05 stale-restore','S04 concurrent-review/reconnect','base/local/reviewer conflict is visibly presented','independent restart/replay verifies no duplicates','stale restore rejection','record two separate subtrials','p95 ratio<=0.75 and upper95% CI<1'],
      'M-team':['original30 seeded authority schedules','each2/5/25-user x unauthorized/stale/disconnect tuple','clock starts at visible denial','Eve remains denied','clock starts at visible conflict','explicitly keep Taylor committed target','after durable server commit before client receipt','clock starts at disconnect detection','exactly one durable effect and editable state','p95 ratio<=0.75 and upper95% CI<1'],
    }
    for gid,words in endpoint_guards.items():
        for word in words:require(word in get(gid).get('action',''),gid+' missing recovery endpoint '+word)
    owners={'D01':'L07','D02':'L01','P01':'L06','P02':'L06','P03':'L06','P04':'L07','P05':'L06','P06':'L04','R01':'L06','R02':'L10','R03':'L10','R04':'L10','R05':'L02','T01':'L04','T02':'L09','T03':'L04','T04':'L04','T05':'L04','T06':'L04','G01':'L05','G02':'L05','G03':'L05','Q01':'L03','Q02':'L11','Q03':'L03','E01':'L11','E02':'L11','E03':'L11','E04':'L11','E05':'L11','O01':'L14','O02':'L14','O03':'L02','S01':'L13','S02':'L13','S03':'L13','S04':'L10','X01':'L01','A01':'L12','A02':'L12','A03':'L12'}
    for gid,owner in owners.items(): require(get(gid).get('primary_owner')==owner,gid+' wrong accountable owner')
    for gid in ['S01','S02','S03','S04']: require(get(gid).get('applicability_id')=='groupshare',gid+' server collapsed to Studio')
    required_map={
      'scenario-1-1':{'D01'},'scenario-1-2':{'D01'},'scenario-1-3':{'D02'},
      'scenario-2-1':{'P01','R01','P05'},'scenario-2-2':{'P02','P03'},'scenario-2-3':{'P02','P03','P04','R01','P05'},'scenario-2-4':{'P02','P03'},
      'scenario-3-1':{'G03','Q01'},'scenario-3-2':{'G03','Q01'},'scenario-3-3':{'Q01','Q02'},'scenario-3-4':{'Q01'},
      'scenario-4-1':{'R02'},'scenario-4-2':{'R03','R04'},'scenario-4-3':{'R03','R04'},'scenario-4-4':{'R05'},
      'scenario-5-1':{'T04'},'scenario-5-2':{'T04'},'scenario-5-3':{'T05'},
      'cap-5':{'T01','T02','T03'},'cap-7':{'G01','G02','G03'},'cap-9':{'E01','E02','E03','E04','E05','T06'},'cap-11':{'S01','S02','S03','S04'},
      'report-deployment-1':{'O01','S01','S02','S03','S04','X01'},'report-advantages-1':{'A03'},'report-advantages-2':{'A01','A02'},
    }
    for sid,needed in required_map.items():
        found={m['gate_id'] for m in mapping if m['source_id']=='trados-'+sid and m['relation']=='requirement'}
        require({'TR-'+g for g in needed}<=found,sid+' independently observable jobs hidden/lost')

    graph={}; edges_by={}
    for g in gates:
        gid=g['gate_id']
        try: edges=json.loads(g['prerequisites_json'])
        except (TypeError,ValueError): edges=None
        if not isinstance(edges,list): errors.append(gid+' malformed prerequisites'); edges=[]
        valid=[]
        for e in edges:
            if not isinstance(e,dict) or set(e)!={'for_state','branch','gate_id','required_state','case_ids'}:
                errors.append(gid+' invalid prerequisite fields'); continue
            if e['for_state'] not in {'matched','exceeded'} or e['required_state'] not in {'matched','exceeded'} or e['branch'] not in {'always','ceiling'}:
                errors.append(gid+' invalid prerequisite state'); continue
            require(e['branch']=='always' or e['for_state']=='exceeded',gid+' conditional match')
            require(e['gate_id'] in by_id,gid+' unknown prerequisite')
            ids=e['case_ids']
            if not isinstance(ids,list) or not ids or not all(isinstance(i,str) for i in ids): errors.append(gid+' missing typed case evidence'); continue
            require(len(set(ids))==len(ids),gid+' duplicate edge evidence')
            require(all(i in by_case and by_case[i]['gate_id']==e['gate_id'] for i in ids),gid+' wrong prerequisite evidence')
            graph.setdefault((gid,e['for_state']),set()).add((e['gate_id'],e['required_state'])); valid.append(e)
        edges_by[gid]=valid
        require(len({(e['for_state'],e['branch'],e['gate_id'],e['required_state']) for e in valid})==len(valid),gid+' duplicate typed edge')
    def has(gid,target,required='matched',state='matched',branch='always',subset=None):
        wanted=subset or [c['case_id'] for c in gc(target)]
        return any(e['gate_id']=='TR-'+target and e['required_state']==required and e['for_state']==state and e['branch']==branch and set(e['case_ids'])==set(wanted) for e in edges_by.get('TR-'+gid,[]))
    for g in gates:
        for d in g['gate_dependencies'].split(';'):
            if d!='none': require(d in by_id and has(g['gate_id'][3:],d[3:]),g['gate_id']+' missing full matched prerequisite')
        if g['gate_kind']=='metric': require(has(g['gate_id'][3:],g['gate_id'][3:],state='exceeded'),g['gate_id']+' exceed bypasses match')
    for gid,target,required,state in [('M-interoperability','M-file-correctness','matched','matched'),('M-file-correctness','M-interoperability','exceeded','exceeded'),('M-resources','M-retrieval','matched','matched'),('M-resources','M-latency','matched','matched'),('M-latency','M-retrieval','matched','matched'),('M-privacy','M-installation','matched','exceeded'),('M-cost','X01','matched','matched')]:
        require(has(gid,target,required,state),gid+' missing/weakened typed '+target)
    resource_times=[c['case_id'] for c in gc('M-task-time') if c['source_gate_id'] in {'TR-T04','TR-G02'}]
    require(len(resource_times)==21,'exact 15 TMX + 6 TBX timing subset incomplete')
    require(has('M-resource-fidelity','M-task-time','exceeded','exceeded',subset=resource_times),'wrong resource timing prerequisite subset')
    retrieval_times=[c['case_id'] for c in gc('M-task-time') if c['source_gate_id'] in {'TR-T02','TR-T03'}]
    require(has('M-retrieval','M-task-time','exceeded','exceeded','ceiling',retrieval_times),'wrong ceiling document/concordance timing subset')
    require('0.80' not in get('M-interoperability').get('match_criterion','') and '20%' not in get('M-interoperability').get('match_criterion',''),'interoperability match requires timing win')
    done=set()
    def visit(node,active):
        if node in active: errors.append('typed state cycle '+str(node)); return
        if node in done: return
        for dep in graph.get(node,[]): visit(dep,active|{node})
        done.add(node)
    for node in graph: visit(node,set())
    return errors

def main():
    ap=argparse.ArgumentParser(description=__doc__); ap.add_argument('--self-test',action='store_true'); args=ap.parse_args()
    data=[read('gates.csv'),read('cases.csv'),read('applicability.csv'),read('source-map.csv'),json.loads((HERE/'source-lock.json').read_text(encoding='utf-8'))]
    errors=check(*data)
    if errors: raise SystemExit('\n'.join(errors))
    mutations=[]
    if args.self_test:
        def reject(label,fn):
            altered=copy.deepcopy(data); fn(altered)
            if not check(*altered): raise SystemExit('accepted invalid mutation: '+label)
            mutations.append(label)
        def gate(x,gid): return next(g for g in x[0] if g['gate_id']=='TR-'+gid)
        def change(x,gid,target,fn):
            g=gate(x,gid); es=json.loads(g['prerequisites_json']); e=next(e for e in es if e['gate_id']=='TR-'+target); fn(es,e); g['prerequisites_json']=json.dumps(es)
        for c in data[1]:
            if c['gate_id'] in {'TR-T01','TR-T04','TR-T05','TR-T06','TR-A03','TR-Q01','TR-E03','TR-E04','TR-S02','TR-P04','TR-G02'}:
                cid=c['case_id']; reject('missing required cell '+cid,lambda x,cid=cid:x[1].__setitem__(slice(None),[c for c in x[1] if c['case_id']!=cid]))
        for c in [c for c in data[1] if c['gate_id']=='TR-S02']:
            cid=c['case_id']
            def flip(x,cid=cid):
                row=next(c for c in x[1] if c['case_id']==cid); v=json.loads(row['variation_setup']); v['expected']='denied' if v['expected']=='allowed' else 'allowed'; row['variation_setup']=json.dumps(v)
            reject('wrong authority '+cid,flip)
        reject('source omitted',lambda x:x[3].__setitem__(slice(None),[m for m in x[3] if m['source_id']!='trados-scenario-4-4']))
        reject('source text rewritten',lambda x:x[3][0].update(source_excerpt='rewritten'))
        reject('hidden target generation',lambda x:[m.update(relation='evidence-context') for m in x[3] if m['gate_id']=='TR-P04'])
        reject('wrong native owner',lambda x:gate(x,'D01').update(primary_owner='L06'))
        reject('server collapsed to standalone',lambda x:gate(x,'S04').update(applicability_id='studio'))
        reject('cloud set silently closed',lambda x:gate(x,'X01').update(gate_kind='implementation'))
        reject('invented matched',lambda x:gate(x,'P03').update(current_result='matched'))
        reject('invented fixture',lambda x:x[1][0].update(fixture_state='materialized'))
        reject('wrong N binding',lambda x:next(c for c in x[1] if c['gate_id']=='TR-T04' and c['corpus_size']=='100001').update(expected_cardinality='100000',last_id='TRU00100000'))
        reject('lost different local segment',lambda x:gate(x,'R03').update(observable_oracle=gate(x,'R03')['observable_oracle'].replace('R5=現地五','R5=旧五')))
        reject('missing no-op',lambda x:x[1].__setitem__(slice(None),[c for c in x[1] if not(c['gate_id']=='TR-P02' and c['edit_variation']=='no-op')]))
        reject('duplicate permission tuple',lambda x:next(c for c in x[1] if c['gate_id']=='TR-T05').update(variation_setup=next(c['variation_setup'] for c in x[1] if c['gate_id']=='TR-T05' and 'existing-sentinel' in c['variation_setup'])))
        reject('missing desktop cost',lambda x:x[1].__setitem__(slice(None),[c for c in x[1] if c['cost_stratum']!='desktop-only']))
        reject('missing cloud Enterprise cost',lambda x:x[1].__setitem__(slice(None),[c for c in x[1] if c['cost_stratum']!='Enterprise-cloud']))
        for gid in ['terminology','qa','cost','retrieval','recovery']:
            reject('lost protocol controls '+gid,lambda x,gid=gid:gate(x,'M-'+gid).update(action='Measure once using a small sample.'))
        def revise(x,gid,field,before,after):
            g=gate(x,gid); g[field]=g[field].replace(before,after)
            if g['gate_kind']=='metric':
                x[4]['metric_protocol_sha256'][g['gate_id']]=digest(g['action']+'\n'+g['match_criterion']+'\n'+g['exceed_criterion'])
        for gid in ['T01','T04','M-retrieval','M-latency','M-resource-fidelity','M-resources']:
            reject('missing full-N fuzzy candidate '+gid,lambda x,gid=gid:revise(x,gid,'fixture_setup','TRU(N-2) source=Ready now?','TRU(N-2) source=Unrelated'))
        reject('small TM substitutes for full N',lambda x:revise(x,'T01','fixture_setup','full-N phase only, never the four-entry diagnostic','four-entry diagnostic only'))
        reject('wrong full-N fuzzy alias',lambda x:revise(x,'T01','fixture_setup','T3=TRU(N-2)','T3=TRU(N)'))
        reject('N expanded instead of replaced',lambda x:revise(x,'T04','fixture_setup','Replace exactly four existing entries within N, never append','Append four new entries beyond N'))
        for gid in ['M-task-time','M-review-time','M-team']:
            reject('tail collapsed to medians with updated lock '+gid,lambda x,gid=gid:revise(x,gid,'action','ceil(0.95*360)=342','median of12 operator medians'))
            reject('tail bootstrap treats trials as operators '+gid,lambda x,gid=gid:revise(x,gid,'action','Bootstrap12 paired operator clusters','Bootstrap360 independent individual trials'))
            reject('original median controls removed '+gid,lambda x,gid=gid:revise(x,gid,'action','3 reset repeats per exact case','one trial per case'))
        reject('task p95 nonregression removed',lambda x:revise(x,'M-task-time','action','Both task-p95 ratios must be<=1 and their upper95% bounds<=1','median time only'))
        reject('review conflict endpoint omitted',lambda x:revise(x,'M-review-time','action','base/local/reviewer conflict is visibly presented','arbitrary timer start'))
        reject('team denied schedule recovery omitted',lambda x:revise(x,'M-team','action','clock starts at visible denial','no recovery measurement on denial'))
        reject('team stale recovery endpoint omitted',lambda x:revise(x,'M-team','action','explicitly keep Taylor committed target','pick any target'))
        reject('team disconnect completion omitted',lambda x:revise(x,'M-team','action','exactly one durable effect and editable state','first reconnect packet'))
        reject('missing typed edge',lambda x:change(x,'M-file-correctness','M-interoperability',lambda es,e:es.remove(e)))
        reject('untyped edge',lambda x:change(x,'M-file-correctness','M-interoperability',lambda es,e:e.pop('required_state')))
        reject('invalid state',lambda x:change(x,'M-file-correctness','M-interoperability',lambda es,e:e.update(required_state='partial')))
        reject('weakened fidelity exceed',lambda x:change(x,'M-file-correctness','M-interoperability',lambda es,e:e.update(required_state='matched')))
        reject('state cycle',lambda x:change(x,'M-interoperability','M-file-correctness',lambda es,e:e.update(required_state='exceeded')))
        reject('wrong timing subset',lambda x:change(x,'M-resource-fidelity','M-task-time',lambda es,e:e.update(case_ids=[next(c['case_id'] for c in x[1] if c['gate_id']=='TR-M-task-time' and c['source_gate_id']=='TR-E01')])) )
    gates,cases,profiles,mapping,_=data
    print(json.dumps(dict(validation='PASS: structural proposal only; independent semantic/runtime review pending',original_inventory_rows=424,original_trados_ids_represented=len({m['source_id'] for m in mapping if m['source_kind']=='immutable-inventory'}),gates_by_kind=dict(Counter(g['gate_kind'] for g in gates)),declared_cases=len(cases),profiles=len(profiles),typed_prerequisite_edges=sum(len(json.loads(g['prerequisites_json'])) for g in gates),scope_obligations=[g['gate_id'] for g in gates if g['gate_kind']=='scope-resolution'],successful_observations=0,rejected_mutation_count=len(mutations),rejected_mutation_families=['all TMX/permission/QA/IME/accessibility/server/package/TBX required cell deletions','all server authority outcomes inverted','source/ownership/edition/scope/state/protocol/evidence/typed prerequisites and real cycle']),indent=2))

if __name__=='__main__': main()
