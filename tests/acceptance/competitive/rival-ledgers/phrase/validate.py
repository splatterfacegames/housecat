"""Validate proposed Phrase ledger structure; never certify semantics or runtime."""
from __future__ import annotations
import argparse, copy, csv, hashlib, itertools, json
from collections import Counter
from pathlib import Path

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[4]
SOURCE_HASHES={
 'docs/competitive/requirements.csv':'6b2e5cdf58a1eddc4bdf1c2f04924f7b664878f597c777ebb38c81d6bfbb4984',
 'docs/competitive/phrase.md':'e46ff2fa6e0f7d43dbb7a81f9174f9a75c2dc5f5d639ae4f28b4cc9855f64539',
 'ATTACK_PLAN.md':'c79c4a12262c9bb8ca766cbc18b370a102022b5dd2ad5687aa4da628ff26740d',
 'MATCH_PLAN.md':'e94d509c6247326a9cb19dac368c213c6af24a39373f9766b83979a6a05e00d2'}
GATE_FIELDS='gate_id,gate_kind,user_job,relevance,fixture_id,fixture_setup,fixture_state,action,observable_oracle,required_variations,primary_owner,support_owners,contract_dependencies,gate_dependencies,rival,product,rival_version,rival_edition_entitlement,rival_deployment,applicability_id,housecat_deployment,source_date,baseline_evidence,metric_gate_ids,current_result,external_blocker,artifact,tested_commit,reviewer,dispatch_review,match_criterion,exceed_criterion,aggregation_rule,prerequisites_json'.split(',')
CASE_FIELDS='case_id,gate_id,variation_setup,os,applicability_id,fixture_state,current_result,artifact,tested_commit,reviewer,source_gate_id,source_case_id,corpus_size,late_id,last_id,expected_cardinality,adapter,cache_mode,segment_count,measurement,cost_stratum,edit_variation,expected_target,replacement_start_utf8,replacement_end_utf8'.split(',')
MAP_FIELDS='source_id,source_kind,source_location,source_sha256,source_excerpt,covered_clause,relation,gate_id,coverage_note'.split(',')
PROFILE_FIELDS='applicability_id,product,version,deployment,entitlement_and_unknowns,source_section'.split(',')
ORIGINAL_IDS={f'phrase-cap-{i}' for i in range(1,13)}|{f'phrase-scenario-{s}-{i}' for s,n in [(1,6),(2,6),(3,7),(4,6),(5,6)] for i in range(1,n+1)}
OS=['Windows','macOS','Linux']; ROUTES=['desktop','CLI','MCP']; EDITORS=['tms-web','tms-desktop-online']; SIZES=['1000','100000','100001','1000000','10000000']
# These independently stated source traps do not read expected tuples from lock.
CRITICAL_MATRICES={
 'PH-Q04':dict(adapter=ROUTES,variation_setup=['confirm','review','completion','direct-status'],applicability_id=EDITORS),
 'PH-Q05':dict(adapter=ROUTES,variation_setup=['writable','no-write-TM','read-only-TM'],applicability_id=EDITORS),
 'PH-E03':dict(os=OS,variation_setup=['Tab','Enter','Esc'],applicability_id=EDITORS),
 'PH-E05':dict(os=OS,variation_setup=['popup-open','popup-closed'],applicability_id=EDITORS),
 'PH-R04':dict(adapter=ROUTES,variation_setup=['immediate-undo','restart-undo','later-edit-conflict'],applicability_id=EDITORS),
 'PH-R06':dict(variation_setup=['off','propagate-only','propagate-confirm','propagate-lock','propagate-confirm-lock','plural-exclusion'],applicability_id=EDITORS),
 'PH-T04':dict(adapter=ROUTES,variation_setup=['TM-only','non-translatable-only','MT-only','mixed-priority'],applicability_id=EDITORS),
 'PH-T01':dict(adapter=ROUTES,variation_setup=['A-B / middle','B-A / middle','A-B / first','B-A / first','A-B / last','B-A / last'],applicability_id=EDITORS),
 'PH-T05':dict(corpus_size=SIZES,adapter=ROUTES),
 'PH-T06':dict(adapter=ROUTES+['shared-service','MXLIFF-handback'],variation_setup=['master-restricted / absent','master-restricted / existing','client-restricted / absent','client-restricted / existing','project-allowed / absent','project-allowed / existing']),
 'PH-W05':dict(variation_setup=['enabled-major-fail','adjudicated-minor-pass','disabled']),
 'PH-W08':dict(adapter=ROUTES+['server-direct'],variation_setup=['authorized','wrong-stage','out-of-range','outsider']),
 'PH-A05':dict(adapter=ROUTES,variation_setup=['create','import','pretranslate','QA','review','export','malformed-input','permission-denied']),
 'PH-P01':dict(adapter=ROUTES,edit_variation=['no-op','single-edit']),
 'PH-M-retrieval':dict(corpus_size=SIZES,cache_mode=['cold','warm'],measurement=['exact-context','fuzzy','fragment']),
 'PH-M-latency':dict(corpus_size=SIZES,cache_mode=['cold','warm'],measurement=['exact-context','fuzzy','typing']),
 'PH-M-resources':dict(corpus_size=SIZES,segment_count=['1000','10000','100000'],cache_mode=['cold','warm']),
 'PH-M-cost':dict(cost_stratum=['desktop-only','on-prem-team','local-MT','consented-cloud-MT'],measurement=['three-year-cost','unaided-onboarding']),
 'PH-M-accessibility':dict(os=OS,variation_setup=[s+' / '+t+' / '+w for s in ['100%','150%','200%'] for t in ['light','dark'] for w in ['1024x768','1920x1080']],measurement=['keyboard','screen-reader','Japanese-IME','RTL','high-contrast']),
}
for gid in ['PH-V01','PH-V02','PH-V03']:
    CRITICAL_MATRICES[gid]=dict(variation_setup=['source / grid-to-preview','source / preview-to-grid','target / grid-to-preview','target / preview-to-grid'],os=OS)
REQUIRED_RELATIONS={
 'phrase-scenario-1-4':{'PH-Q03','PH-Q04','PH-Q05','PH-Q06'},
 'phrase-scenario-2-3':{'PH-R01','PH-R02','PH-R03','PH-R04'},
 'phrase-scenario-2-4':{'PH-R05'},
 'phrase-scenario-3-5':{'PH-T01'},
 'phrase-scenario-4-4':{'PH-V01','PH-V02','PH-V03'},
 'phrase-scenario-5-3':{'PH-W02','PH-W03','PH-W04','PH-W05'},
 'phrase-scenario-5-6':{'PH-W08','PH-W09','PH-O05','PH-S01'},
 'phrase-cap-11':{'PH-A01','PH-A02','PH-A03','PH-A04','PH-A05'},
 'phrase-report-strings':{'PH-V04'},
 'phrase-report-protection':{'PH-T05','PH-T06','PH-O03'},
 'phrase-plan-mxliff':{'PH-P01'},
}
OWNERS={**{f'PH-R{i:02}':'L02' for i in range(1,7)},'PH-Q01':'L05','PH-Q04':'L03','PH-Q05':'L04','PH-Q06':'L10','PH-T01':'L04','PH-T05':'L04','PH-T06':'L04','PH-V01':'L07','PH-V02':'L08','PH-V03':'L07','PH-V04':'L12','PH-W05':'L10','PH-W06':'L04','PH-W08':'L13','PH-W09':'L10','PH-A03':'L13','PH-A04':'L01','PH-A05':'L13','PH-A06':'L12','PH-A07':'L12','PH-O01':'L14','PH-O04':'L13','PH-O05':'L10','PH-S01':'L01','PH-P01':'L06'}
CROSS=[('PH-M-interoperability','PH-M-file-correctness','matched','matched','always'),('PH-M-file-correctness','PH-M-interoperability','exceeded','exceeded','always'),('PH-M-latency','PH-M-retrieval','matched','matched','always'),('PH-M-resources','PH-M-retrieval','matched','matched','always'),('PH-M-resources','PH-M-latency','matched','matched','always'),('PH-M-linguistic','PH-M-ai','exceeded','exceeded','ceiling'),('PH-M-privacy','PH-M-installation','matched','exceeded','always'),('PH-M-team','PH-O03','matched','matched','always')]
def read(name):
    with (HERE/name).open(encoding='utf-8-sig',newline='') as f:return list(csv.DictReader(f))
def check(gates,cases,mapping,profiles,lock):
    errors=[]
    def need(ok,msg):
        if not ok: errors.append(msg)
    for rows,fields,label in [(gates,GATE_FIELDS,'gate'),(cases,CASE_FIELDS,'case'),(mapping,MAP_FIELDS,'map'),(profiles,PROFILE_FIELDS,'profile')]:
        need(bool(rows),label+' rows absent')
        for row in rows: need(list(row)==fields,label+' schema differs from accepted v2.1')
    need(lock.get('files')==SOURCE_HASHES,'source lock differs from immutable baseline')
    for path,want in SOURCE_HASHES.items():need(hashlib.sha256((ROOT/path).read_bytes()).hexdigest()==want,'immutable source changed '+path)
    with (ROOT/'docs/competitive/requirements.csv').open(encoding='utf-8-sig',newline='') as f: inventory=list(csv.DictReader(f))
    source={r['requirement_id']:r for r in inventory if r['requirement_id'].startswith('phrase-')}
    need(len(inventory)==lock['inventory_rows']==424,'original inventory count changed')
    need(set(source)==set(lock['phrase_inventory_ids'])==ORIGINAL_IDS,'original Phrase IDs changed')
    by={g['gate_id']:g for g in gates}; bc={c['case_id']:c for c in cases}; bp={p['applicability_id']:p for p in profiles}
    need(len(by)==len(gates),'duplicate gate');need(len(bc)==len(cases),'duplicate case');need(len(bp)==len(profiles),'duplicate profile')
    need(set(by)==set(lock['execution_contract']['required_gate_ids']),'required gate removed')
    for gid,owner in OWNERS.items():need(by.get(gid,{}).get('primary_owner')==owner,gid+' owner changed')
    for gid in ['PH-A04','PH-S01','PH-S02','PH-S03']:need(by.get(gid,{}).get('gate_kind')=='scope-resolution',gid+' unresolved scope erased')
    for g in gates:
        gid=g['gate_id']
        need(gid.startswith('PH-') and g['gate_kind'] in ['implementation','metric','scope-resolution'],gid+' invalid identity/kind')
        need(g['relevance']=='required',gid+' silent exclusion')
        need(g['current_result']=='unassessed' and g['dispatch_review']=='pending-L00-L15',gid+' unsupported success/dispatch')
        need(g['fixture_state']=='specified-not-materialized' and not any(g[x] for x in ['artifact','tested_commit','reviewer']),gid+' invented evidence')
        for field in ['fixture_setup','action','observable_oracle','match_criterion','exceed_criterion','required_variations','aggregation_rule','external_blocker','contract_dependencies','rival_edition_entitlement','baseline_evidence']:
            need(bool(g[field].strip()),gid+' missing '+field)
        need(len(g['fixture_setup'])>70 and len(g['action'])>40 and len(g['observable_oracle'])>60,gid+' nonconcrete procedure')
        need(g['primary_owner'] in {f'L{i:02}' for i in range(1,15)},gid+' invalid owner')
        need(g['primary_owner'] not in g['support_owners'].split(';'),gid+' repeated owner')
        need(g['applicability_id'] in bp,gid+' invalid profile')
        need(any(c['gate_id']==gid for c in cases),gid+' no observations')
        need(any(m['gate_id']==gid for m in mapping),gid+' no source')
        if g['gate_kind']=='implementation':need(bool(g['metric_gate_ids']),gid+' no metric')
        for mid in filter(None,g['metric_gate_ids'].split(';')):need(by.get(mid,{}).get('gate_kind')=='metric',gid+' invalid metric link')
        if g['gate_kind']=='metric':
            need(g['primary_owner']=='L01',gid+' wrong measurement owner')
            need('95%' in g['exceed_criterion'] and any(x.isdigit() for x in g['exceed_criterion']),gid+' missing numerical uncertainty rule')
            need(g['observable_oracle']=='MATCH: '+g['match_criterion']+' EXCEED: '+g['exceed_criterion'],gid+' predicate drift')
            for key,value in lock['metric_protocols'].get(gid,{}).items():need(g[key]==value,gid+' preregistered controls/threshold changed '+key)
    need(len({g['action'] for g in gates})==len(gates),'generic action repeated')
    need(len({g['observable_oracle'] for g in gates})==len(gates),'generic oracle repeated')
    represented=set()
    for m in mapping:
        sid=m['source_id'];need(m['gate_id'] in by,'dangling source gate')
        need(m['relation'] in ['requirement','fixture','baseline-context','evidence-context','metric'],'invalid relation')
        need(bool(m['covered_clause']) and m['covered_clause'] in m['source_excerpt'],'nonverbatim covered clause')
        need(hashlib.sha256(m['source_excerpt'].encode()).hexdigest()==m['source_sha256'],'source hash mismatch')
        if m['source_kind']=='immutable-inventory':
            represented.add(sid);need(sid in source and m['source_excerpt']==source[sid]['source wording'],'source wording altered')
        else:
            need(m['source_kind'] in ['report-context','plan-context'],'unknown source kind')
            path='MATCH_PLAN.md' if m['source_kind']=='plan-context' else 'docs/competitive/phrase.md'
            need(m['source_excerpt'] in (ROOT/path).read_text(encoding='utf-8'),'additional clause absent from actual source')
    need(represented==ORIGINAL_IDS,'source coverage incomplete')
    for sid,expected in {**lock['required_source_relations'],**REQUIRED_RELATIONS}.items():
        actual={m['gate_id'] for m in mapping if m['source_id']==sid and m['relation'] in ['requirement','metric']}
        need(set(expected)<=actual,sid+' requirement hidden or omitted')
    for c in cases:
        cid=c['case_id'];need(c['gate_id'] in by and c['applicability_id'] in bp,cid+' dangling gate/profile')
        need(c['current_result']=='unassessed' and c['fixture_state']=='specified-not-materialized',cid+' unsupported observation')
        need(not any(c[x] for x in ['artifact','tested_commit','reviewer']),cid+' invented evidence')
        if c['corpus_size'] and c['gate_id']!='PH-M-terminology':
            try:
                n=int(c['corpus_size']);need(c['corpus_size'] in SIZES and c['late_id']==f'U{n-1:06d}' and c['last_id']==f'U{n:06d}' and c['expected_cardinality']==str(n),cid+' N bindings wrong')
            except ValueError:errors.append(cid+' invalid corpus size')
        if c['source_gate_id']:need(c['source_gate_id'] in by,cid+' missing source gate')
        if c['source_case_id']:
            src=bc.get(c['source_case_id']);need(src is not None and src['gate_id']==c['source_gate_id'],cid+' invalid source case')
            if src:
                for f in ['os','applicability_id','adapter','corpus_size','late_id','last_id','expected_cardinality','cache_mode','segment_count','edit_variation']:
                    need(c[f]==src[f],cid+' source dimension drift '+f)
    for gid,d in lock['execution_contract']['matrices'].items():
        dims=d['dimensions'];actual=Counter(tuple(c[k] for k in dims) for c in cases if c['gate_id']==gid)
        need(actual==Counter(itertools.product(*dims.values())),gid+' declared matrix incomplete/replaced')
    for gid,dims in CRITICAL_MATRICES.items():
        actual=Counter(tuple(c[k] for k in dims) for c in cases if c['gate_id']==gid)
        need(actual==Counter(itertools.product(*dims.values())),gid+' independent required matrix incomplete/replaced')
    inherited_metrics=['task-time','file-correctness','interoperability','resource-fidelity','review','software','automation','installation','portability']
    for name in inherited_metrics:
        gid='PH-M-'+name
        if gid not in by:continue
        deps=by[gid]['gate_dependencies'].split(';')
        expected=Counter(c['case_id'] for c in cases if c['gate_id'] in deps)
        actual=Counter(c['source_case_id'] for c in cases if c['gate_id']==gid)
        need(actual==expected,gid+' does not measure every declared source workflow')
    for c in cases:
        if c['gate_id']=='PH-M-cost':need(c['applicability_id']=={'desktop-only':'desktop-only','on-prem-team':'tms-team','local-MT':'local-mt','consented-cloud-MT':'cloud-mt'}.get(c['cost_stratum']),c['case_id']+' cost profile drift')
        if c['gate_id']=='PH-E03':
            need(c['expected_target']==('前圧後' if c['variation_setup']=='Esc' else '前圧力逃し弁後') and c['replacement_start_utf8']=='3' and c['replacement_end_utf8']=='6',c['case_id']+' autocomplete replacement oracle drift')
        if c['gate_id']=='PH-E04':
            need(c['expected_target']=={'TM':'前弁を開く後','term':'前弁後','paired-tag':'前<g id="1">Open</g>後'}.get(c['variation_setup']) and c['replacement_start_utf8']=='3' and c['replacement_end_utf8']=='3',c['case_id']+' insertion oracle drift')
    # Evidence-specific caveats, not copied introductory summaries.
    need(by.get('PH-V04',{}).get('applicability_id')=='strings-jobsync-figma','Strings/JobSync dependency collapsed into TMS')
    need(by.get('PH-W05',{}).get('applicability_id')=='tms-lqa','LQA plan caveat lost')
    need(by.get('PH-A04',{}).get('applicability_id')=='tms-github-beta','beta connector collapsed')
    need(by.get('PH-O01',{}).get('applicability_id')=='tms-desktop-offline','offline limitation collapsed')
    for gid,phrases in {'PH-T01':['First chooses 開店','insertion order'], 'PH-T05':['Exactly N','unsupported conversion cannot pass'], 'PH-R04':['前の訳/reviewed','下書き/draft','conflict'], 'PH-R06':['plural','excluded'], 'PH-W05':['score10','score2','Disabled'], 'PH-S01':['unresolved','counted'], 'PH-V04':['TMS-alone cannot certify','JobSync']}.items():
        text=by.get(gid,{}).get('observable_oracle','')+by.get(gid,{}).get('fixture_setup','')
        for phrase in phrases:need(phrase in text,gid+' lost semantic safeguard '+phrase)
    need('20%' not in by.get('PH-M-interoperability',{}).get('match_criterion',''),'handoff match incorrectly requires gain')
    # Independent semantic guards for the reviewer-found counterexamples.
    safeguards={
      'PH-T04':{'fixture_setup':['TU-C source=Close valve target=弁を閉鎖する','Close valve→弁を閉じる','TM exact > non-translatable copy > MT fallback'],
                'observable_oracle':['S2=弁を閉鎖する from TU-C','requests exactly2 for [S2,S6]','requests exactly1 for [S6]','replay adds zero requests/revisions']},
      'PH-R06':{'fixture_setup':['one source=Yes.','other source=Yes.','K singular source=Yes.','same language/context/voice as A'],
                'observable_oracle':['K=はい confirmed locked','J one=一個 and other=複数','revisions1 with zero propagation receipts']},
      'PH-M-retrieval':{'fixture_setup':['Override exactly five existing IDs within N (never append)','U(N-4) source=Open target=開く','U(N-3) source=Open target=おう','U(N-2) source=Open target=後期の開店','U(N-1) source=Open target=開店'],
                'action':['Q05 Close expects U(N)','i=10..44','i=50..79','i=80..108','Q100 Please Open the shop.','No query asks for overwritten Item N-1','Bootstrap paired independent query IDs within family','Average repeats within each query','latency blocks never supply quality uncertainty']},
      'PH-M-linguistic':{'exceed_criterion':['typed exact AI post-edit-time cases exceeded','post-edit time improves>=20%','A cost-only AI win cannot satisfy this ceiling']},
      'PH-M-ai':{'exceed_criterion':['post-edit-time cases exceed only when post-edit time improves>=20%','inference-cost case or cost-only win cannot substantiate an exceeded post-edit-time prerequisite']},
    }
    for gid,fields_needed in safeguards.items():
        for field,phrases in fields_needed.items():
            for phrase in phrases:need(phrase in by.get(gid,{}).get(field,''),gid+' missing reviewed semantic control '+phrase)
    retrieval_action=by.get('PH-M-retrieval',{}).get('action','')
    need('bootstrap blocks' not in retrieval_action and 'median paired block-p95 ratios' not in retrieval_action,'retrieval quality uses latency sampling units')
    edge_by={};graph={};fields={'for_state','branch','gate_id','required_state','case_ids'}
    for g in gates:
        gid=g['gate_id']
        try: es=json.loads(g['prerequisites_json'])
        except (ValueError,TypeError):es=None
        need(isinstance(es,list),gid+' malformed typed prerequisites');es=es if isinstance(es,list) else []
        valid=[]
        for e in es:
            if not isinstance(e,dict) or set(e)!=fields:errors.append(gid+' invalid typed edge fields');continue
            if e['for_state'] not in ['matched','exceeded'] or e['required_state'] not in ['matched','exceeded'] or e['branch'] not in ['always','ceiling']:errors.append(gid+' invalid state/branch');continue
            need(e['branch']=='always' or e['for_state']=='exceeded',gid+' conditional match')
            need(e['gate_id'] in by,gid+' unknown prerequisite')
            cs=e['case_ids']
            if not isinstance(cs,list) or not cs or not all(isinstance(c,str) for c in cs):errors.append(gid+' invalid evidence list');continue
            need(len(cs)==len(set(cs)),gid+' duplicate evidence case')
            need(all(c in bc and bc[c]['gate_id']==e['gate_id'] for c in cs),gid+' wrong prerequisite evidence gate')
            graph.setdefault((gid,e['for_state']),set()).add((e['gate_id'],e['required_state']));valid.append(e)
        edge_by[gid]=valid
        need(len({(e['for_state'],e['branch'],e['gate_id'],e['required_state']) for e in valid})==len(valid),gid+' duplicate typed edge')
    def has(gid,target,required='matched',state='matched',branch='always',selected=None):
        return any(e['gate_id']==target and e['required_state']==required and e['for_state']==state and e['branch']==branch and (selected is None or set(e['case_ids'])==set(selected)) for e in edge_by.get(gid,[]))
    for g in gates:
        gid=g['gate_id']
        for dep in g['gate_dependencies'].split(';'):
            if dep!='none':need(has(gid,dep,selected=[c['case_id'] for c in cases if c['gate_id']==dep]),gid+' untyped/incomplete dependency '+dep)
        if g['gate_kind']=='metric':need(has(gid,gid,state='exceeded',selected=[c['case_id'] for c in cases if c['gate_id']==gid]),gid+' exceed bypasses own matched state')
    for row in CROSS:need(has(*row),row[0]+' missing required typed cross edge')
    post_edit=[c['case_id'] for c in cases if c['gate_id']=='PH-M-ai' and c['measurement']=='post-edit-time']
    need(len(post_edit)==4 and has('PH-M-linguistic','PH-M-ai','exceeded','exceeded','ceiling',post_edit),'linguistic ceiling lacks exact post-edit evidence; cost-only gain is insufficient')
    for consumer,subset,branch in [('PH-M-resource-fidelity',{'PH-T05'},'always'),('PH-M-retrieval',{'PH-T01','PH-T02'},'ceiling')]:
        selected=[c['case_id'] for c in cases if c['gate_id']=='PH-M-task-time' and c['source_gate_id'] in subset]
        need(bool(selected) and has(consumer,'PH-M-task-time','exceeded','exceeded',branch,selected),consumer+' wrong exact timed prerequisite subset')
    done=set()
    def visit(node,active):
        if node in active:errors.append('typed state cycle '+str(node));return
        if node in done:return
        for dep in graph.get(node,set()):visit(dep,active|{node})
        done.add(node)
    for node in graph:visit(node,set())
    return errors

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--self-test',action='store_true');args=parser.parse_args()
    data=[read('gates.csv'),read('cases.csv'),read('source-map.csv'),read('applicability.csv'),json.loads((HERE/'source-lock.json').read_text(encoding='utf-8'))]
    errors=check(*data)
    if errors:raise SystemExit('\n'.join(errors))
    rejected=[]
    if args.self_test:
        def reject(label,mutate):
            x=copy.deepcopy(data);mutate(x)
            if not check(*x):raise SystemExit('accepted invalid mutation '+label)
            rejected.append(label)
        def gate(x,gid):return next(g for g in x[0] if g['gate_id']==gid)
        def change_edge(x,consumer,target,mutate):
            g=gate(x,consumer);es=json.loads(g['prerequisites_json']);e=next(e for e in es if e['gate_id']==target);mutate(es,e);g['prerequisites_json']=json.dumps(es)
        reject('missing original ID',lambda x:x[2].__setitem__(slice(None),[m for m in x[2] if m['source_id']!='phrase-scenario-5-6']))
        reject('enterprise exclusion reinstated',lambda x:[m.update(relation='evidence-context') for m in x[2] if m['source_id']=='phrase-scenario-5-6'])
        reject('Strings falsely standalone TMS',lambda x:gate(x,'PH-V04').update(applicability_id='tms-web'))
        reject('LQA plan caveat removed',lambda x:gate(x,'PH-W05').update(applicability_id='tms-web'))
        reject('beta connector omitted',lambda x:gate(x,'PH-A04').update(gate_kind='implementation'))
        reject('wrong preview owner',lambda x:gate(x,'PH-V03').update(primary_owner='L06'))
        reject('unsupported success',lambda x:gate(x,'PH-R04').update(current_result='matched'))
        reject('invented artifact',lambda x:x[1][0].update(artifact='claimed-pass.mp4'))
        reject('source text altered',lambda x:x[2][0].update(source_excerpt='source changed'))
        reject('blank oracle',lambda x:gate(x,'PH-Q04').update(observable_oracle=''))
        reject('exact undo weakened',lambda x:gate(x,'PH-R04').update(observable_oracle='Clear target on undo.'))
        reject('first boundary ambiguity accepted',lambda x:gate(x,'PH-T01').update(observable_oracle='Boundary may be ambiguous and pass.'))
        reject('plural exclusion missing',lambda x:gate(x,'PH-R06').update(observable_oracle='Ordinary repeats propagate.'))
        reject('TM candidate absent',lambda x:gate(x,'PH-T04').update(fixture_setup=gate(x,'PH-T04')['fixture_setup'].replace('TU-C source=Close valve target=弁を閉鎖する','No TM candidate')))
        reject('mixed precedence unspecified',lambda x:gate(x,'PH-T04').update(fixture_setup=gate(x,'PH-T04')['fixture_setup'].replace('TM exact > non-translatable copy > MT fallback','choose any source order')))
        reject('mixed pretranslation requests MT despite TM hit',lambda x:gate(x,'PH-T04').update(observable_oracle=gate(x,'PH-T04')['observable_oracle'].replace('requests exactly1 for [S6]','requests exactly2 for [S2,S6]')))
        reject('plural source does not repeat donor',lambda x:gate(x,'PH-R06').update(fixture_setup=gate(x,'PH-R06')['fixture_setup'].replace('one source=Yes.','one source=One item')))
        reject('plural exclusion lacks positive singular control',lambda x:gate(x,'PH-R06').update(fixture_setup=gate(x,'PH-R06')['fixture_setup'].replace('K singular source=Yes.','K singular source=Different')))
        reject('Door retrieval unit absent',lambda x:gate(x,'PH-M-retrieval').update(fixture_setup=gate(x,'PH-M-retrieval')['fixture_setup'].replace('U(N-4) source=Open target=開く','U(N-4) source=Unrelated target=別')))
        reject('wrong-voice retrieval unit absent',lambda x:gate(x,'PH-M-retrieval').update(fixture_setup=gate(x,'PH-M-retrieval')['fixture_setup'].replace('U(N-3) source=Open target=おう','U(N-3) source=Unrelated target=別')))
        def revised_protocol(x,gid,field,before,after):
            g=gate(x,gid);g[field]=g[field].replace(before,after);x[4]['metric_protocols'][gid][field]=g[field]
            if field in ['match_criterion','exceed_criterion']:g['observable_oracle']='MATCH: '+g['match_criterion']+' EXCEED: '+g['exceed_criterion']
        reject('overwritten Item N-1 queried despite updated lock',lambda x:revised_protocol(x,'PH-M-retrieval','action','Q100 Please Open the shop.','Q100 Please check Item N-1.'))
        reject('latency blocks substituted for query bootstrap despite updated lock',lambda x:revised_protocol(x,'PH-M-retrieval','action','Bootstrap paired independent query IDs within family','Bootstrap latency blocks within family'))
        reject('cost-only AI success substitutes for post-edit threshold despite updated lock',lambda x:revised_protocol(x,'PH-M-ai','exceed_criterion','post-edit-time cases exceed only when post-edit time improves>=20%','post-edit-time cases exceed when time or cost improves>=20%'))
        reject('linguistic ceiling selects inference cost cases',lambda x:change_edge(x,'PH-M-linguistic','PH-M-ai',lambda es,e:e.update(case_ids=[c['case_id'] for c in x[1] if c['gate_id']=='PH-M-ai' and c['measurement']=='inference-cost'])))
        reject('linguistic ceiling admits all AI cases',lambda x:change_edge(x,'PH-M-linguistic','PH-M-ai',lambda es,e:e.update(case_ids=[c['case_id'] for c in x[1] if c['gate_id']=='PH-M-ai'])))
        # Check every actual critical matrix observation, not only one example.
        for c in data[1]:
            if c['gate_id'] in CRITICAL_MATRICES:
                cid=c['case_id'];reject('missing matrix cell '+cid,lambda x,cid=cid:x[1].__setitem__(slice(None),[c for c in x[1] if c['case_id']!=cid]))
        for gid in ['PH-T06','PH-W08','PH-T01']:
            rows=[c for c in data[1] if c['gate_id']==gid]
            for i,c in enumerate(rows):
                cid=c['case_id'];replacement=rows[(i+1)%len(rows)]['variation_setup']
                reject('replaced permission/context tuple '+cid,lambda x,cid=cid,replacement=replacement:next(c for c in x[1] if c['case_id']==cid).update(variation_setup=replacement))
        reject('wrong N cardinality',lambda x:next(c for c in x[1] if c['gate_id']=='PH-T05').update(expected_cardinality='1000000'))
        reject('QA adjudication removed',lambda x:gate(x,'PH-M-qa').update(action='Time errors.'))
        reject('cost workload removed',lambda x:gate(x,'PH-M-cost').update(action='Compare license prices.'))
        reject('metric link removed',lambda x:gate(x,'PH-R01').update(metric_gate_ids=''))
        reject('autocomplete prefix doubled',lambda x:next(c for c in x[1] if c['gate_id']=='PH-E03').update(expected_target='前圧圧力逃し弁後'))
        reject('missing cross edge',lambda x:change_edge(x,'PH-M-file-correctness','PH-M-interoperability',lambda es,e:es.remove(e)))
        reject('untyped edge',lambda x:change_edge(x,'PH-M-file-correctness','PH-M-interoperability',lambda es,e:e.pop('required_state')))
        reject('invalid prerequisite state',lambda x:change_edge(x,'PH-M-file-correctness','PH-M-interoperability',lambda es,e:e.update(required_state='partial')))
        reject('weakened ceiling timing prerequisite',lambda x:change_edge(x,'PH-M-file-correctness','PH-M-interoperability',lambda es,e:e.update(required_state='matched')))
        reject('real state cycle',lambda x:change_edge(x,'PH-M-interoperability','PH-M-file-correctness',lambda es,e:e.update(required_state='exceeded')))
        reject('wrong timed resource subset',lambda x:change_edge(x,'PH-M-resource-fidelity','PH-M-task-time',lambda es,e:e.update(case_ids=[next(c['case_id'] for c in x[1] if c['gate_id']=='PH-M-task-time' and c['source_gate_id']=='PH-E03')])))
        reject('handoff superiority required for match',lambda x:gate(x,'PH-M-interoperability').update(match_criterion='20% faster required for match'))
    print(json.dumps({'validation':'PASS: structural proposal only; independent semantic review and runtime acceptance pending','original_inventory_rows':424,'original_phrase_ids':len(ORIGINAL_IDS),'gates_by_kind':dict(Counter(g['gate_kind'] for g in data[0])),'cases':len(data[1]),'profiles':len(data[3]),'source_edges':len(data[2]),'typed_edges':sum(len(json.loads(g['prerequisites_json'])) for g in data[0]),'unresolved_scope':[g['gate_id'] for g in data[0] if g['gate_kind']=='scope-resolution'],'successful_observations':0,'rejected_mutations':len(rejected)},indent=2))

if __name__=='__main__':main()
