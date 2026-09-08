"""Validate proposed Smartcat structure and rejection controls, not runtime parity."""
from __future__ import annotations
import argparse
import copy
import csv
import hashlib
import itertools
import json
import subprocess
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[4]  # rival-ledgers/smartcat is one level deeper than pilot
PILOT = ROOT / 'tests/acceptance/competitive/ledger-pilot'
OS = ['Windows','macOS','Linux']
ROUTES = ['desktop','CLI','MCP']
SIZES = ['1000','100000','100001','1000000','10000000']
SCOPES = {'SC-D09','SC-D10','SC-V04','SC-V05'}
SOURCE_FILES = ['docs/competitive/smartcat.md','docs/competitive/requirements.csv','ATTACK_PLAN.md','MATCH_PLAN.md']
METRICS = {'task-time','retrieval','latency','file-correctness','resource-fidelity','terminology','qa','linguistic','recovery','team','privacy','installation','resources','accessibility','interoperability','cost'}
def read_csv(path):
    with path.open(encoding='utf-8-sig',newline='') as f:
        return list(csv.DictReader(f))
def sha(data):return hashlib.sha256(data).hexdigest()
def required_matrices():
    """Expected products derived from this rival's procedures, independent of lock counts."""
    expected={}
    def matrix(gid, fields, values):expected['SC-'+gid]=(fields,Counter(values))
    for gid in ['T06','T07']:
        matrix(gid,('corpus_size','adapter'),itertools.product(SIZES,ROUTES))
    matrix('E06',('os','variation_setup'),itertools.product(OS,['Japanese IME; popup open','Japanese IME; popup closed']))
    matrix('T08',('variation_setup',),[(' / '.join(t),) for t in itertools.product(['master-restricted','client-restricted','project-allowed'],ROUTES+['service'],['absent','preexisting'])])
    for gid in ['Q07','Q08']:
        matrix(gid,('variation_setup',),[(' / '.join(t),) for t in itertools.product(ROUTES,['interactive','bulk'],['term','tag'])])
    matrix('Q09',('variation_setup',),[(' / '.join(t),) for t in itertools.product(ROUTES,['interactive','bulk'],['term','tag','punctuation'],['warn','ignore'])])
    matrix('H02',('variation_setup',),[(' / '.join(t),) for t in itertools.product(['A','B','C','D'],['s01','s11'],['edit','approve'],ROUTES+['service'])])
    matrix('A08',('variation_setup',),[(' / '.join(t),) for t in itertools.product(['503','timeout','refused'],['none','selected-backup'])])
    matrix('O04',('os','variation_setup'),itertools.product(OS,['fresh','upgrade','interrupted-upgrade','restore']))
    for gid in ['D01','D03','D04','D07','D08']:
        matrix(gid,('edit_variation',),[(v,) for v in ['no-op','single-edit','translated-output']])
    for gid in ['D05','D06']:
        matrix(gid,('edit_variation',),[(v,) for v in ['no-op','single-edit']])
    matrix('D02',('variation_setup',),[(v,) for v in ['comments','tracked changes','fields','unsupported objects']])
    matrix('A06',('variation_setup',),[(v,) for v in ['accept a','reject b','approve unchanged c','blocking final approval']])
    matrix('V02',('variation_setup',),[(v,) for v in ['offline artifact','on-prem task','conflicting return']])
    matrix('V03',('variation_setup',),[(v,) for v in ['export payable','duplicate invoice','mismatched amount','record settlement reference']])
    for gid in ['M-retrieval','M-latency']:
        matrix(gid,('corpus_size','cache_mode'),itertools.product(SIZES,['cold','warm']))
    matrix('M-resources',('corpus_size','segment_count'),itertools.product(SIZES,['1000','10000','100000']))
    for gid in ['M-terminology','M-qa']:
        matrix(gid,('variation_setup','measurement'),[(locale+' / '+measurement,measurement) for locale,measurement in itertools.product(['en-fr','en-ja','en-ar'],['quality','operator-correction-time'])])
    matrix('M-linguistic',('variation_setup','applicability_id'),[(pair+' / '+pid,pid) for pair,pid in itertools.product(['en-fr','en-ja'],['local-ai','ai'])])
    matrix('M-recovery',('variation_setup','source_gate_id'),[(workflow+' / '+fault,'SC-'+workflow) for workflow,fault in itertools.product(['T02','T04','E05','H06','A10','O03'],['crash','disk-full','write-failure','disconnect','stale-response'])])
    matrix('M-team',('variation_setup',),[(f'users={users} / {schedule}',) for users,schedule in itertools.product([2,5,25],['range-write','stage-approval','concurrent-edit','disconnect-retry'])])
    matrix('M-privacy',('os','variation_setup'),itertools.product(OS,['offline','loopback','LAN','consented-cloud','disabled-cloud']))
    matrix('M-installation',('os','variation_setup'),itertools.product(OS,['fresh','upgrade','interrupted-upgrade','restore','100-hour-soak']))
    matrix('M-accessibility',('os','variation_setup','source_gate_id'),[(os,f'{scale}% / {theme} / {layout} / {mode} / {task}','SC-'+task) for os,scale,theme,layout,mode,task in itertools.product(OS,[100,150,200],['light','dark'],['1024x768','1920x1080'],['keyboard','screen-reader'],['E01','E02','E03','E04','E06','Q01','H03','A06'])])
    matrix('M-cost',('cost_stratum','applicability_id'),[('desktop-only','local'),('on-prem-team','team'),('local-MT','local-ai'),('consented-cloud-MT','ai'),('vendor-outsourcing','vendors')])
    return expected

def check(gates,mapping,cases,profiles,lock,source_blobs):
    errors=[]
    def require(ok,msg):
        if not ok:errors.append(msg)
    require(set(lock.get('files',{}))==set(SOURCE_FILES),'source file lock set changed')
    for name in SOURCE_FILES:
        current=(ROOT/name).read_bytes()
        require(sha(current)==lock.get('files',{}).get(name),'immutable source hash changed: '+name)
        require(current.replace(b'\r\n',b'\n')==source_blobs[name].replace(b'\r\n',b'\n'),'source differs from dispatched Git base: '+name)
    require(lock.get('source_base')=='30bca26','source base changed')
    inventory=read_csv(ROOT/'docs/competitive/requirements.csv')
    source={r['requirement_id']:r for r in inventory if r['requirement_id'].startswith('smartcat-')}
    require(len(inventory)==lock.get('inventory_rows')==424,'inventory cardinality changed')
    require(sorted(source)==lock.get('smartcat_inventory_ids'),'original Smartcat IDs changed')
    by_id={r['gate_id']:r for r in gates};by_case={r['case_id']:r for r in cases};by_profile={r['applicability_id']:r for r in profiles}
    require(len(by_id)==len(gates) and len(by_case)==len(cases) and len(by_profile)==len(profiles),'duplicate gate/case/profile')
    expected_ids={f'SC-{prefix}{n:02}' for prefix,end in [('E',6),('T',9),('G',1),('Q',9),('H',7),('A',10),('D',10),('O',4),('V',5)] for n in range(1,end+1)} | {'SC-M-'+m for m in METRICS}
    require(set(by_id)==expected_ids,'missing/extra gate obligations')
    for rows,ref in [(gates,'cafetran-gates.csv'),(cases,'cases.csv'),(mapping,'source-map.csv'),(profiles,'applicability.csv')]:
        schema=list(read_csv(PILOT/ref)[0])
        require(all(list(r)==schema for r in rows),'v2.1 schema drift: '+ref)
    require({g['gate_id'] for g in gates if g['gate_kind']=='scope-resolution'}==SCOPES,'unresolved scope erased/reclassified')
    owners={**{f'SC-E{i:02}':'L11' for i in [1,2,3,4,6]},'SC-E05':'L02',**{f'SC-T{i:02}':'L04' for i in range(1,10)},'SC-G01':'L05',**{f'SC-Q{i:02}':'L03' for i in range(1,10)},**{f'SC-H{i:02}':'L10' for i in [1,3,4,5]},**{f'SC-H{i:02}':'L13' for i in [2,6,7]},**{f'SC-A{i:02}':'L12' for i in [1,2,3,4,7,8,9,10]},'SC-A05':'L10','SC-A06':'L10',**{f'SC-D{i:02}':'L07' for i in [1,2,3,4]},'SC-D05':'L06','SC-D06':'L06','SC-D07':'L08','SC-D08':'L08',**{x:'L01' for x in SCOPES},'SC-O01':'L14','SC-O02':'L12','SC-O03':'L14','SC-O04':'L14',**{f'SC-V{i:02}':'L10' for i in [1,2,3]}}
    for g in gates:
        gid=g['gate_id']
        require(g['primary_owner']==owners.get(gid,'L01'),gid+' wrong user-job owner')
        require(g['primary_owner'] not in g['support_owners'].split(';'),gid+' duplicate owner')
        require(g['gate_kind'] in {'implementation','metric','scope-resolution'},gid+' invalid kind')
        require(g['relevance']=='required',gid+' hidden scope exclusion')
        require(g['current_result']=='unassessed' and g['dispatch_review']=='pending-L00-L15',gid+' unsupported acceptance/dispatch')
        require(g['fixture_state']=='specified-not-materialized',gid+' invented fixture')
        require(not any(g[k] for k in ['artifact','tested_commit','reviewer']),gid+' invented evidence')
        for k in ['user_job','fixture_setup','action','observable_oracle','match_criterion','exceed_criterion','aggregation_rule','external_blocker','contract_dependencies','rival_edition_entitlement']:
            require(bool(g[k].strip()) and len(g[k])>20,gid+' missing concrete '+k)
        require(g['applicability_id'] in by_profile,gid+' missing profile')
        require(any(c['gate_id']==gid for c in cases),gid+' missing case')
        require(any(m['gate_id']==gid for m in mapping),gid+' missing source')
        if g['gate_kind']=='implementation':require(bool(g['metric_gate_ids']),gid+' no measurement link')
        if g['gate_kind']=='metric':
            require('95%' in g['observable_oracle'] and any(ch.isdigit() for ch in g['observable_oracle']),gid+' missing quantitative predicate')
            protocol=sha(json.dumps([g[k] for k in ['fixture_setup','action','match_criterion','exceed_criterion','aggregation_rule']],ensure_ascii=False).encode())
            require(protocol==lock.get('metric_protocol_sha256',{}).get(gid),gid+' registered workload/adjudication/threshold changed')
            require(g['observable_oracle']=='MATCH: '+g['match_criterion']+' EXCEED: '+g['exceed_criterion'],gid+' predicate/oracle drift')
        for mid in filter(None,g['metric_gate_ids'].split(';')):require(mid in by_id and by_id[mid]['gate_kind']=='metric',gid+' invalid metric link')
    require(len({g['action'] for g in gates})==len(gates),'generic duplicate action')
    require(len({g['observable_oracle'] for g in gates})==len(gates),'generic duplicate oracle')
    require({p['applicability_id'] for p in profiles}=={'editor','team','ai','local-ai','local','vendors'}|{'format-'+x for x in ['DOCX','XLSX','PPTX','XLIFF-1.2','XLIFF-2.x','SRT','VTT','other','Storyline']},'applicability scope drift')
    for p in profiles:require(any(word in p['entitlement_and_unknowns'].lower() for word in ['unknown','unresolved','not established','absent','not enumerated','no smartcat offline']),p['applicability_id']+' missing entitlement/version uncertainty')
    report=(ROOT/'docs/competitive/smartcat.md').read_text(encoding='utf-8');plan=(ROOT/'ATTACK_PLAN.md').read_text(encoding='utf-8')
    for m in mapping:
        require(m['gate_id'] in by_id,'dangling mapping')
        require(m['source_kind'] in {'immutable-inventory','report-context','plan'},'invalid source kind')
        require(m['relation'] in {'requirement','fixture','baseline-context','evidence-context','metric'},'invalid source relation')
        require(m['covered_clause'] and m['covered_clause'] in m['source_excerpt'],'nonverbatim covered clause')
        require(sha(m['source_excerpt'].encode())==m['source_sha256'],'source excerpt hash mismatch')
        if m['source_kind']=='immutable-inventory':require(m['source_id'] in source and source[m['source_id']]['source wording']==m['source_excerpt'],'original source text changed')
        else:require(m['source_excerpt'] in (report if m['source_kind']=='report-context' else plan),'context not in full source')
    require({m['source_id'] for m in mapping if m['source_kind']=='immutable-inventory'}==set(source),'original IDs not covered')
    keys=['source_id','gate_id','relation','covered_clause']
    require(Counter(tuple(m[k] for k in keys) for m in mapping)==Counter(tuple(m[k] for k in keys) for m in lock.get('required_mapping_edges',[])),'source-to-job clause mapping changed')
    for sid,targets in {'smartcat-scenario-1-4':{'SC-T03','SC-T04'},'smartcat-scenario-2-3':{'SC-Q07','SC-Q08'},'smartcat-scenario-2-5':{'SC-Q07','SC-Q08','SC-Q09'},'smartcat-scenario-3-3':{'SC-H03','SC-H04','SC-H05'},'smartcat-scenario-4-3':{'SC-A06','SC-A07'},'smartcat-scenario-5-4':{'SC-D03','SC-D04'},'smartcat-report-verdict-business':{'SC-V01','SC-V02','SC-V03','SC-V04','SC-V05'}}.items():
        require(targets <= {m['gate_id'] for m in mapping if m['source_id']==sid and m['relation']=='requirement'},sid+' conjunction/local counterpart hidden as context')
    for c in cases:
        cid=c['case_id'];require(c['gate_id'] in by_id and c['applicability_id'] in by_profile,cid+' dangling gate/profile')
        require(c['current_result']=='unassessed' and c['fixture_state']=='specified-not-materialized',cid+' unsupported case evidence')
        require(not any(c[k] for k in ['artifact','tested_commit','reviewer']),cid+' invented observation')
        require(bool(c['variation_setup'].strip()),cid+' missing bound variation')
        if c['corpus_size']:
            try:
                n=int(c['corpus_size']);require(str(n) in SIZES,cid+' unexpected N')
                require(c['late_id']==f'u{n-1:07d}' and c['last_id']==f'u{n:07d}' and c['expected_cardinality']==str(n),cid+' wrong size-bound IDs/count')
            except ValueError:errors.append(cid+' invalid N')
        if c['source_case_id']:
            orig=by_case.get(c['source_case_id']);require(orig is not None,cid+' missing source case')
            if orig:
                require(c['source_gate_id']==orig['gate_id'],cid+' source gate mismatch')
                for k in ['os','applicability_id','corpus_size','late_id','last_id','expected_cardinality','adapter','cache_mode','segment_count','edit_variation']:
                    require(c[k]==orig[k],cid+' timed fixture dimension drift '+k)
    for gid,(fields,expected) in required_matrices().items():
        actual=Counter(tuple(c[k] for k in fields) for c in cases if c['gate_id']==gid)
        require(actual==expected,gid+' required Cartesian matrix collapsed')
    for mid in ['task-time','file-correctness','interoperability','resource-fidelity']:
        gid='SC-M-'+mid
        deps=set(by_id.get(gid,{}).get('gate_dependencies','').split(';'))
        expected=Counter(c['case_id'] for c in cases if c['gate_id'] in deps)
        actual=Counter(c['source_case_id'] for c in cases if c['gate_id']==gid)
        require(actual==expected,gid+' does not observe every declared implementation cohort')
    require(all(c['expected_target']=='日本語' for c in cases if c['gate_id']=='SC-E06'),'IME target oracle changed')
    required_tokens={
        'SC-T03':['stable logical identity','old Ouvrez la porte. recoverable','rival actual version policy'],
        'SC-T04':['actor A, guard/early','no duplicate'],
        'SC-T07':['Exactly N','Unknown conversion cannot pass preservation until resolved'],
        'SC-H02':['A/s01 and B/s11','C/s01 and C/s11','forged actor fields'],
        'SC-A06':['Ouvrez un compte.','rejected b remains','final approval'],
        'SC-A08':['No-fallback visibly fails','127.0.0.1:8912','no undisclosed cloud switch'],
        'SC-D02':['tracked New/Old','DATE instruction','never count refusal'],
        'SC-V03':['EUR100','replay does not duplicate','No real money'],
        'SC-V04':['required unresolved','accounting CSV alone cannot certify'],
        'SC-V05':['unresolved required','public reach or uptime'],
    }
    for gid,tokens in required_tokens.items():
        for token in tokens:require(token in by_id.get(gid,{}).get('observable_oracle',''),gid+' lost semantic guard: '+token)
    require('20%' not in by_id.get('SC-M-interoperability',{}).get('match_criterion',''),'handoff match requires superiority')

    # Graph vertices are (gate,state); self exceeded->matched is valid.
    graph={};edges_by_gate={}
    fields={'for_state','branch','gate_id','required_state','case_ids'}
    for g in gates:
        gid=g['gate_id']
        try:edges=json.loads(g['prerequisites_json'])
        except (ValueError,TypeError):edges=None
        if not isinstance(edges,list):errors.append(gid+' malformed prerequisites');edges=[]
        valid=[]
        for e in edges:
            if not isinstance(e,dict) or set(e)!=fields:errors.append(gid+' malformed typed edge fields');continue
            if e['for_state'] not in {'matched','exceeded'} or e['required_state'] not in {'matched','exceeded'} or e['branch'] not in {'always','ceiling'}:errors.append(gid+' invalid prerequisite state');continue
            require(e['branch']=='always' or e['for_state']=='exceeded',gid+' conditional match prerequisite')
            require(e['gate_id'] in by_id,gid+' unknown prerequisite gate')
            ids=e['case_ids']
            if not isinstance(ids,list) or not ids or not all(isinstance(x,str) for x in ids):errors.append(gid+' missing typed evidence cases');continue
            require(len(set(ids))==len(ids),gid+' duplicate evidence cases')
            require(all(cid in by_case and by_case[cid]['gate_id']==e['gate_id'] for cid in ids),gid+' unrelated prerequisite evidence')
            graph.setdefault((gid,e['for_state']),set()).add((e['gate_id'],e['required_state']));valid.append(e)
        require(len({(e['for_state'],e['branch'],e['gate_id'],e['required_state']) for e in valid})==len(valid),gid+' duplicate state edge')
        edges_by_gate[gid]=valid
    def has(gid,target,state='matched',required='matched',branch='always',selected=None):
        return any(e['gate_id']==target and e['for_state']==state and e['required_state']==required and e['branch']==branch and set(e['case_ids'])==set(selected if selected is not None else [c['case_id'] for c in cases if c['gate_id']==target]) for e in edges_by_gate.get(gid,[]))
    for g in gates:
        for dep in g['gate_dependencies'].split(';'):
            if dep!='none':require(has(g['gate_id'],dep),g['gate_id']+' missing full typed dependency '+dep)
        if g['gate_kind']=='metric':require(has(g['gate_id'],g['gate_id'],state='exceeded'),g['gate_id']+' exceed bypasses matched state')
    for consumer,target,state,required in [('SC-M-interoperability','SC-M-file-correctness','matched','matched'),('SC-M-file-correctness','SC-M-interoperability','exceeded','exceeded'),('SC-M-latency','SC-M-retrieval','matched','matched'),('SC-M-resources','SC-M-retrieval','matched','matched'),('SC-M-resources','SC-M-latency','matched','matched'),('SC-M-privacy','SC-M-installation','exceeded','matched')]:require(has(consumer,target,state,required),consumer+' weakened/missing typed cross-metric prerequisite '+target)
    for consumer,subset,branch in [('SC-M-resource-fidelity',{'SC-T07','SC-G01'},'always'),('SC-M-retrieval',{'SC-T05','SC-T06'},'ceiling')]:
        selected=[c['case_id'] for c in cases if c['gate_id']=='SC-M-task-time' and c['source_gate_id'] in subset]
        require(len(selected)==(16 if consumer=='SC-M-resource-fidelity' else 17),consumer+' incomplete timed source subset')
        require(has(consumer,'SC-M-task-time','exceeded','exceeded',branch,selected),consumer+' wrong timed evidence subset')
    done=set()
    def visit(node,active):
        if node in active:errors.append('typed prerequisite cycle: '+str(node));return
        if node in done:return
        for dep in graph.get(node,set()):visit(dep,active|{node})
        done.add(node)
    for node in graph:visit(node,set())
    return errors

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--self-test',action='store_true');args=parser.parse_args()
    inputs=[read_csv(HERE/'gates.csv'),read_csv(HERE/'source-map.csv'),read_csv(HERE/'cases.csv'),read_csv(HERE/'applicability.csv'),json.loads((HERE/'source-lock.json').read_text(encoding='utf-8'))]
    # Compare real Git blobs, not merely hashes supplied by this proposal's author.
    source_blobs={name:subprocess.check_output(['git','show','30bca26:'+name],cwd=ROOT) for name in SOURCE_FILES}
    errors=check(*inputs,source_blobs)
    if errors:raise SystemExit('\n'.join(errors))
    mutations=[]
    if args.self_test:
        def reject(label,mutate):
            x=copy.deepcopy(inputs);mutate(x)
            if not check(*x,source_blobs):raise SystemExit('invalid mutation accepted: '+label)
            mutations.append(label)
        def change_gate(x,gid,**kw):next(g for g in x[0] if g['gate_id']==gid).update(**kw)
        def change_edge(x,consumer,target,operation):
            g=next(g for g in x[0] if g['gate_id']==consumer);es=json.loads(g['prerequisites_json']);e=next(e for e in es if e['gate_id']==target);operation(es,e);g['prerequisites_json']=json.dumps(es)
        reject('unauthorized matched gate',lambda x:change_gate(x,'SC-T02',current_result='matched'))
        reject('invented fixture',lambda x:x[2][0].update(fixture_state='materialized'))
        reject('wrong TM owner',lambda x:change_gate(x,'SC-T02',primary_owner='L12'))
        reject('wrong native PPTX owner',lambda x:change_gate(x,'SC-D04',primary_owner='L06'))
        reject('silent marketplace exclusion',lambda x:change_gate(x,'SC-V05',relevance='excluded'))
        reject('payment scope relabeled implemented',lambda x:change_gate(x,'SC-V04',gate_kind='implementation'))
        reject('business counterparts hidden as context',lambda x:[m.update(relation='evidence-context') for m in x[1] if m['source_id']=='smartcat-report-verdict-business'])
        reject('lost original ID',lambda x:x[1].__setitem__(slice(None),[m for m in x[1] if m['source_id']!='smartcat-scenario-1-4']))
        reject('altered immutable source wording',lambda x:x[1][0].update(source_excerpt='shortened source'))
        reject('forged source hash',lambda x:x[4]['files'].__setitem__('docs/competitive/smartcat.md','0'*64))
        reject('original ID set changed',lambda x:x[4]['smartcat_inventory_ids'].pop())
        reject('generic duplicated oracle',lambda x:x[0][1].update(observable_oracle=x[0][0]['observable_oracle']))
        reject('unlinked implementation',lambda x:change_gate(x,'SC-T04',metric_gate_ids=''))
        reject('wrong N late unit',lambda x:next(c for c in x[2] if c['gate_id']=='SC-T07' and c['corpus_size']=='1000').update(late_id='u0100000',expected_cardinality='100001'))
        # Delete every small critical matrix cell; replace representative cells
        # in the larger accessibility and permissions products without changing count.
        for gid in ['SC-E06','SC-T06','SC-T07','SC-Q07','SC-Q08','SC-A08','SC-M-cost','SC-D02','SC-D05','SC-D06','SC-A06','SC-V02','SC-V03']:
            for c in inputs[2]:
                if c['gate_id']!=gid:continue
                cid=c['case_id']
                reject('missing matrix cell '+cid,lambda x,cid=cid:x[2].__setitem__(slice(None),[c for c in x[2] if c['case_id']!=cid]))
        for gid in ['SC-T08','SC-Q09','SC-H02','SC-O04','SC-M-retrieval','SC-M-latency','SC-M-resources','SC-M-team','SC-M-installation','SC-M-privacy','SC-M-accessibility']:
            rows=[c for c in inputs[2] if c['gate_id']==gid]
            # every actual permission tuple and every OS input stratum; large
            # accessible product sampled at both ends and all twelve mode/layout strata.
            selected=rows if gid in {'SC-T08','SC-Q09','SC-H02'} else rows[::max(1,len(rows)//12)]
            fields=required_matrices()[gid][0]
            for c in selected:
                other=rows[(rows.index(c)+1)%len(rows)];replacement={k:other[k] for k in fields};cid=c['case_id']
                reject('replaced tuple '+cid,lambda x,cid=cid,replacement=replacement:next(c for c in x[2] if c['case_id']==cid).update(**replacement))
        reject('missing timed export',lambda x:x[2].__setitem__(slice(None),[c for c in x[2] if not(c['gate_id']=='SC-M-task-time' and c['source_gate_id']=='SC-T07' and c['corpus_size']=='100001')]))
        reject('timed fixture dimension drift',lambda x:next(c for c in x[2] if c['gate_id']=='SC-M-task-time' and c['source_gate_id']=='SC-T07').update(adapter='service'))
        for gid in ['SC-M-qa','SC-M-terminology','SC-M-linguistic','SC-M-cost']:
            reject('lost workload/gold controls '+gid,lambda x,gid=gid:change_gate(x,gid,action='Measure an easy example and claim lower cost.'))
        reject('missing typed prerequisite',lambda x:change_edge(x,'SC-M-file-correctness','SC-M-interoperability',lambda es,e:es.remove(e)))
        reject('invalid prerequisite fields',lambda x:change_edge(x,'SC-M-file-correctness','SC-M-interoperability',lambda es,e:e.pop('required_state')))
        reject('invalid prerequisite state',lambda x:change_edge(x,'SC-M-file-correctness','SC-M-interoperability',lambda es,e:e.update(required_state='partial')))
        reject('weakened ceiling evidence',lambda x:change_edge(x,'SC-M-file-correctness','SC-M-interoperability',lambda es,e:e.update(required_state='matched')))
        reject('real state graph cycle',lambda x:change_edge(x,'SC-M-interoperability','SC-M-file-correctness',lambda es,e:e.update(required_state='exceeded')))
        reject('unrelated speed win',lambda x:change_edge(x,'SC-M-resource-fidelity','SC-M-task-time',lambda es,e:e.update(case_ids=[next(c['case_id'] for c in x[2] if c['gate_id']=='SC-M-task-time' and c['source_gate_id']=='SC-V01')])) )
        reject('match improperly requires speed win',lambda x:change_gate(x,'SC-M-interoperability',match_criterion='Requires 20% faster handoff.'))
    gates,mapping,cases,profiles,_=inputs
    print(json.dumps(dict(validation='PASS: structure only; semantic reconciliation and runtime acceptance pending',original_inventory_rows=424,original_smartcat_source_ids=len({m['source_id'] for m in mapping if m['source_kind']=='immutable-inventory'}),gates_by_kind=dict(Counter(g['gate_kind'] for g in gates)),declared_cases=len(cases),profiles=len(profiles),source_map_edges=len(mapping),typed_prerequisite_edges=sum(len(json.loads(g['prerequisites_json'])) for g in gates),unresolved_scope=sorted(SCOPES),successful_observations=0,rejected_mutation_count=len(mutations)),indent=2))
if __name__=='__main__':main()
