"""Validate Weblate proposal structure and rejection regressions; never product parity."""
import argparse
import copy
import csv
import hashlib
import itertools
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[4]
sys.dont_write_bytecode=True
from protocol_data import linguistic_accepts
CORRECTION_GOLD_SHA256='1e6e6484434abe1377b1205249bda4e3867c2be39fe26b7ca4ab61546a3eaf1c'
SCHEMAS={
 'gates.csv':'gate_id,gate_kind,user_job,relevance,fixture_id,fixture_setup,fixture_state,action,observable_oracle,required_variations,primary_owner,support_owners,contract_dependencies,gate_dependencies,rival,product,rival_version,rival_edition_entitlement,rival_deployment,applicability_id,housecat_deployment,source_date,baseline_evidence,metric_gate_ids,current_result,external_blocker,artifact,tested_commit,reviewer,dispatch_review,match_criterion,exceed_criterion,aggregation_rule,prerequisites_json'.split(','),
 'cases.csv':'case_id,gate_id,variation_setup,os,applicability_id,fixture_state,current_result,artifact,tested_commit,reviewer,source_gate_id,source_case_id,corpus_size,late_id,last_id,expected_cardinality,adapter,cache_mode,segment_count,measurement,cost_stratum,edit_variation,expected_target,replacement_start_utf8,replacement_end_utf8'.split(','),
 'applicability.csv':'applicability_id,product,version,deployment,entitlement_and_unknowns,source_section'.split(','),
 'source-map.csv':'source_id,source_kind,source_location,source_sha256,source_excerpt,covered_clause,relation,gate_id,coverage_note'.split(',')}
SOURCE_HASHES={'docs/competitive/weblate.md':'964d983568f77aa9730d05a0afa232b85133709469dced8c228b217a20ed079a','docs/competitive/requirements.csv':'6b2e5cdf58a1eddc4bdf1c2f04924f7b664878f597c777ebb38c81d6bfbb4984'}
OS=['Windows','macOS','Linux']; ROUTES=['desktop','CLI','MCP']; TEAM=['UI','API','CLI','MCP']
ICU=['valid-nested','missing-other','argument-type-change','unbalanced-brace','valid-ja-selector-difference','valid-offset-ordinal','placeholder-missing','placeholder-extra','valid-literals']
METRICS=['file-correctness','interoperability','software','task-time','recovery','qa','resource-fidelity','retrieval','latency','resources','team','automation','privacy','installation','accessibility','linguistic','cost']
REQUIRED_LINKS={
 'weblate-scenario-1-3':{'WL-P01','WL-P02','WL-P03'},
 'weblate-scenario-2-4':{'WL-F03','WL-F04','WL-F05','WL-F06','WL-Q01','WL-Q02','WL-Q03','WL-S01'},
 'weblate-scenario-3-4':{'WL-G04'}, 'weblate-scenario-3-6':{'WL-G06'},
 'weblate-scenario-4-3':{'WL-G09','WL-G10'},'weblate-scenario-4-5':{'WL-T05'},
 'weblate-scenario-5-3':{'WL-T02','WL-T03','WL-T05','WL-T06'},
 'weblate-scenario-5-4':{'WL-T08','WL-O01'},'weblate-scenario-5-5':{'WL-T08'},
 'weblate-scenario-5-6':{'WL-Q01','WL-Q03'},
 'weblate-scenario-5-7':{'WL-Q01','WL-Q02','WL-Q03','WL-F05','WL-F06'},
 'weblate-cap-2':{'WL-G03','WL-G05','WL-G06','WL-G07','WL-G08','WL-S02'},
 'weblate-cap-3':{'WL-G09','WL-G10','WL-G11'},
 'weblate-cap-7':{'WL-Q01','WL-Q02','WL-Q03','WL-F05','WL-F06'},
 'weblate-cap-8':{'WL-T02','WL-T03','WL-T04','WL-T08'},
 'weblate-cap-9':{'WL-T01','WL-T05','WL-T09'},
 'weblate-cap-10':{'WL-T06','WL-T07'},
 'weblate-cap-12':{'WL-O01','WL-O02','WL-O03','WL-T08'},
 'weblate-report-icu-addendum':{'WL-Q01','WL-Q02','WL-Q03','WL-F05','WL-F06'},
 'weblate-report-limits-1':{'WL-O01','WL-G01','WL-A01','WL-T08'},
 'weblate-report-limits-2':{'WL-O05'},'weblate-report-limits-3':{'WL-O04'},
 'weblate-report-limits-4':{'WL-O02','WL-G10','WL-G03','WL-T02','WL-P01','WL-F01'},
}
def read(path):
    with path.open(encoding='utf-8-sig',newline='') as f: return list(csv.DictReader(f))
def load():
    return [read(HERE/'gates.csv'),read(HERE/'source-map.csv'),read(HERE/'cases.csv'),read(HERE/'applicability.csv'),json.loads((HERE/'source-lock.json').read_text(encoding='utf-8')),json.loads((HERE/'protocol-gold.json').read_text(encoding='utf-8'))]

def check(gates,mapping,cases,profiles,lock,gold):
    errors=[]
    def req(ok,msg):
        if not ok: errors.append(msg)
    encoded=(json.dumps(gold,ensure_ascii=False,indent=2)+'\n').encode()
    req(hashlib.sha256(encoded).hexdigest()==CORRECTION_GOLD_SHA256,'frozen correction gold changed')
    req(lock.get('correction_gold_sha256')==CORRECTION_GOLD_SHA256,'correction gold lock drift')
    if errors:return errors
    for name,data in [('gates.csv',gates),('source-map.csv',mapping),('cases.csv',cases),('applicability.csv',profiles)]:
        req(bool(data) and all(list(r)==SCHEMAS[name] for r in data),'v2.1 schema differs: '+name)
    if errors: return errors
    req(lock.get('files')==SOURCE_HASHES,'source lock differs from independently pinned base hashes')
    for path,digest in SOURCE_HASHES.items(): req(hashlib.sha256((ROOT/path).read_bytes()).hexdigest()==digest,'immutable source changed: '+path)
    inventory=read(ROOT/'docs/competitive/requirements.csv')
    req(len(inventory)==lock.get('inventory_rows')==424,'original inventory row count changed')
    originals={r['requirement_id']:r for r in inventory if r['requirement_id'].startswith('weblate-')}
    req(sorted(originals)==lock.get('weblate_inventory_ids'),'original Weblate IDs changed')
    req(lock.get('schema_version')=='2.1','schema version changed')
    by_id={g['gate_id']:g for g in gates}; by_case={c['case_id']:c for c in cases}; by_profile={p['applicability_id']:p for p in profiles}
    grouped=defaultdict(list)
    for c in cases: grouped[c['gate_id']].append(c)
    req(len(by_id)==len(gates),'duplicate gate');req(len(by_case)==len(cases),'duplicate case');req(len(by_profile)==len(profiles),'duplicate profile')
    expected_ids={'WL-P01','WL-P02','WL-P03','WL-S01','WL-S02','WL-A01','WL-A02','WL-U01'}|{f'WL-F{n:02}' for n in range(1,14)}|{f'WL-Q{n:02}' for n in range(1,4)}|{f'WL-G{n:02}' for n in range(1,12)}|{f'WL-T{n:02}' for n in range(1,10)}|{f'WL-O{n:02}' for n in range(1,6)}|{'WL-M-'+m for m in METRICS}
    req(set(by_id)==expected_ids,'required job/metric/scope IDs changed; reviewed expansion needed')
    for g in gates:
        gid=g['gate_id']
        req(g['gate_kind'] in ['implementation','metric','scope-resolution'],gid+' invalid kind')
        req(g['current_result']=='unassessed' and g['dispatch_review']=='pending-L00-L15',gid+' unsupported success/dispatch')
        req(g['relevance']=='required' and g['fixture_state']=='specified-not-materialized',gid+' scope/acquisition claim')
        req(not any(g[k] for k in ['artifact','tested_commit','reviewer']),gid+' invented runtime evidence')
        req(g['applicability_id'] in by_profile,gid+' unknown profile')
        for field in ['fixture_id','fixture_setup','action','observable_oracle','match_criterion','exceed_criterion','aggregation_rule','contract_dependencies','rival_edition_entitlement','external_blocker','user_job']:
            req(bool(g[field].strip()),gid+' missing '+field)
        req(len(g['fixture_setup'])>100 and len(g['action'])>80 and len(g['observable_oracle'])>100,gid+' nonconcrete procedure')
        req(g['primary_owner'] in {f'L{i:02}' for i in range(1,15)},gid+' invalid owner')
        req(g['primary_owner'] not in g['support_owners'].split(';'),gid+' owner repeated in support')
        req(all(s in {f'L{i:02}' for i in range(1,15)} for s in g['support_owners'].split(';') if s),gid+' invalid support owner')
        req(bool(grouped[gid]),gid+' no cases');req(any(m['gate_id']==gid for m in mapping),gid+' no source mapping')
        for dep in g['gate_dependencies'].split(';'): req(dep=='none' or dep in by_id,gid+' dangling dependency')
        for mid in filter(None,g['metric_gate_ids'].split(';')): req(mid in by_id and by_id[mid]['gate_kind']=='metric',gid+' invalid metric link')
        if g['gate_kind']=='implementation': req(bool(g['metric_gate_ids']),gid+' no quantitative metric')
        if g['gate_kind']=='metric':
            req(g['primary_owner']=='L01' and '95%' in g['exceed_criterion'],gid+' missing measurement/statistical contract')
            req(g['observable_oracle']=='MATCH: '+g['match_criterion']+' EXCEED: '+g['exceed_criterion'],gid+' rendered predicates drift')
            req(g['action'].endswith(lock.get('protocol_controls','!invalid')),gid+' lost common measurement controls')
        if gid in {'WL-S01','WL-S02'}: req(g['gate_kind']=='scope-resolution',gid+' unresolved scope reclassified')
    req(len({g['action'] for g in gates})==len(gates),'duplicated parent action');req(len({g['observable_oracle'] for g in gates})==len(gates),'duplicated parent oracle')
    owners={'WL-P01':'L08','WL-P02':'L08','WL-P03':'L10','WL-Q01':'L03','WL-Q02':'L03','WL-Q03':'L08','WL-G04':'L02','WL-T01':'L13','WL-T05':'L02','WL-T09':'L13','WL-U01':'L11','WL-A01':'L13','WL-A02':'L04','WL-O04':'L12','WL-O05':'L12'}
    owners.update({f'WL-F{n:02}':'L06' if n in [11,12] else 'L08' for n in range(1,14)})
    owners.update({f'WL-G{n:02}':'L13' for n in [1,2,3,5,6,7,8,9,10,11]})
    owners.update({f'WL-T{n:02}':'L10' for n in [2,3,4,6,7,8]})
    owners.update({f'WL-O{n:02}':'L14' for n in [1,2,3]})
    for gid,owner in owners.items(): req(by_id.get(gid,{}).get('primary_owner')==owner,gid+' wrong implementation owner')
    for m in mapping:
        req(m['gate_id'] in by_id,'dangling source edge');req(m['relation'] in {'requirement','fixture','baseline-context','evidence-context','metric'},'invalid relation')
        req(bool(m['covered_clause']) and m['covered_clause'] in m['source_excerpt'],'nonverbatim covered clause')
        req(hashlib.sha256(m['source_excerpt'].encode()).hexdigest()==m['source_sha256'],'source excerpt hash differs')
        if m['source_kind']=='immutable-inventory': req(m['source_id'] in originals and m['source_excerpt']==originals[m['source_id']]['source wording'],'original source text changed')
        else:
            path='docs/competitive/weblate.md' if m['source_kind']=='report-context' else 'ATTACK_PLAN.md'
            req(m['source_kind'] in ['report-context','plan-context'] and m['source_excerpt'] in (ROOT/path).read_text(encoding='utf-8'),'context is not in original source')
    req({m['source_id'] for m in mapping if m['source_kind']=='immutable-inventory'}==set(originals),'original-ID coverage missing')
    for sid,needed in REQUIRED_LINKS.items(): req(needed<={m['gate_id'] for m in mapping if m['source_id']==sid and m['relation']=='requirement'},sid+' lost implementation scope or conjunction')
    for n in range(1,13): req(any(m['source_id']==f'weblate-cap-{n}' and m['relation']=='requirement' for m in mapping),'capability hidden as context')
    params={}
    for c in cases:
        cid=c['case_id'];req(c['gate_id'] in by_id and c['applicability_id'] in by_profile,cid+' dangling case/profile')
        req(c['current_result']=='unassessed' and c['fixture_state']=='specified-not-materialized',cid+' invented result/acquisition')
        req(not any(c[k] for k in ['artifact','tested_commit','reviewer']),cid+' invented case evidence')
        try:
            v=json.loads(c['variation_setup']);req(isinstance(v,dict) and bool(v),cid+' invalid parameters');params[cid]=v if isinstance(v,dict) else {}
        except (ValueError,TypeError): errors.append(cid+' malformed parameters');params[cid]={}
        v=params[cid]
        for key,field in [('os','os'),('adapter','adapter'),('cache','cache_mode'),('N','corpus_size'),('segments','segment_count'),('cost_stratum','cost_stratum'),('edit','edit_variation')]:
            if key in v: req(str(v[key])==c[field],cid+' parameter/column mismatch: '+key)
        if c['corpus_size']:
            try:
                n=int(c['corpus_size']);req(n in [1000,100000,1000000,10000000],cid+' wrong resource size')
                req((c['late_id'],c['last_id'],c['expected_cardinality'])==(f'U{n-1:07}',f'U{n:07}',str(n)),cid+' wrong N-bound IDs/count')
            except ValueError: errors.append(cid+' invalid N')
        if c['source_case_id']:
            source=by_case.get(c['source_case_id']);req(source is not None and source['gate_id']==c['source_gate_id'],cid+' invalid source-case reference')
            if source:
                for field in ['os','applicability_id','corpus_size','late_id','last_id','expected_cardinality','adapter','cache_mode','segment_count','edit_variation']:
                    req(c[field]==source[field],cid+' source dimension drift: '+field)
                for k,value in json.loads(source['variation_setup']).items(): req(v.get(k)==value,cid+' inherited source parameter drift: '+k)
    def matrix(gid,**axes):
        expected=Counter(itertools.product(*axes.values()))
        actual=Counter(tuple(params[c['case_id']].get(k) for k in axes) for c in grouped['WL-'+gid])
        req(actual==expected,'WL-'+gid+' required matrix mismatch '+','.join(axes))
    matrix('P01',initial=['populated','empty'],adapter=ROUTES)
    matrix('P02',initial=['populated','empty'],edit=['no-op','six-form-edit'],adapter=ROUTES)
    matrix('P03',adapter=ROUTES)
    for n in range(1,14): matrix(f'F{n:02}',edit=['no-op','single-edit'],adapter=ROUTES,**({'dialect':['2.0','2.1','2.2']} if n==12 else {'dialect':['utf8-reader','iso8859-1-escaped']} if n==10 else {}))
    matrix('Q01',format=['ICU-generic','ARB','FormatJS'],variant=ICU,adapter=TEAM)
    matrix('Q02',format=['ICU-generic','ARB','FormatJS'],adapter=TEAM)
    matrix('Q03',format=['ICU-generic','ARB','FormatJS'],adapter=ROUTES,message=['nested-retain','nested-pruned','offset','ordinal','literals'])
    matrix('G03',adapter=ROUTES,fault=['success','expired-credentials','interrupted-fetch'])
    matrix('G04',adapter=['desktop','CLI','MCP','API'],update=['add-change-remove','rename-explicit','malformed'])
    for gid in ['G06','G07']: matrix(gid,adapter=ROUTES,permission=['allowed','denied'])
    matrix('G08',trigger=['webhook','scheduled-maintenance','manual-refresh'],fault=['valid-retry','stale','forged','interrupted'])
    matrix('G09',resolution=['local','incoming','combine'],adapter=ROUTES)
    matrix('G10',recovery=['abort','reset-reapply','squash-divergence'],adapter=ROUTES)
    matrix('G11',operation=['refresh','push','source-update'],adapter=TEAM)
    matrix('T01',actor=['t','r','a','o'],scope=['in-ja','out-language','out-project'],operation=['read','edit','export'],adapter=TEAM)
    matrix('T02',actor=['t','r','a','o'],scope=['in-ja','out-language'],adapter=TEAM)
    matrix('T03',decision=['accept','reject'],adapter=TEAM);matrix('T04',adapter=TEAM)
    matrix('T05',first_adapter=TEAM,second_adapter=TEAM)
    matrix('T07',adapter=TEAM,notifications=['enabled','disabled'])
    matrix('T08',adapter=ROUTES,os=OS);matrix('T09',users=[2,5,25])
    matrix('A01',domain=['project','file','segment','TM','glossary','QA','Git'],adapter=TEAM)
    matrix('A02',N=[1000,100000,1000000],adapter=ROUTES)
    matrix('O01',os=OS)
    matrix('O02',path=['fresh-install','backup-restore','lost-server-restore'])
    matrix('O03',os=OS,path=['upgrade','interrupted-upgrade','disk-full','corrupt-backup'])
    matrix('O04',endpoint=['loopback','LAN','consented-cloud'],fault=['success','503','malformed','delayed-cancel','stale-edit'])
    matrix('U01',os=OS,picker=['open','closed'],scale=[100,150,200],theme=['light','dark'],input=['keyboard','screen-reader'])
    for name in ['retrieval','latency']: matrix('M-'+name,N=[1000,100000,1000000,10000000],cache=['cold','warm'])
    matrix('M-resources',N=[1000,100000,1000000,10000000],segments=[1000,10000,100000],cache=['cold','warm'])
    matrix('M-qa',language=['en','ja','ar'],format=['ICU-generic','ARB','FormatJS'],measurement=['quality','operator-correction-time'])
    matrix('M-linguistic',language=['en-ja','en-ar'],profile=['local-mt','cloud-mt','voice'],measurement=['blinded-quality','post-edit-time-cost'])
    req(Counter((c['cost_stratum'],c['applicability_id']) for c in grouped['WL-M-cost'])==Counter([('solo-no-MT','solo'),('on-prem-team','team'),('local-MT','local-mt'),('consented-cloud-MT','cloud-mt')]),'cost strata missing/replaced')
    for c in cases:
        v=params[c['case_id']]
        if c['gate_id'] in ['WL-Q01','WL-Q02','WL-Q03'] and v.get('format') in ['ARB','FormatJS']: req(c['applicability_id']=='format-'+v['format'],'ICU format applicability collapsed')
    inherited=set(METRICS)-{'retrieval','latency','resources','cost','linguistic','qa'}
    for name in inherited:
        gid='WL-M-'+name;g=by_id.get(gid,{})
        sources=[c for c in cases if c['gate_id'] in g.get('gate_dependencies','').split(';')]
        expected=[]
        for source in sources:
            if name=='team':
                users=[params[source['case_id']]['users']] if 'users' in params[source['case_id']] else [2,5,25]
                expected.extend((source['case_id'],n) for n in users)
            elif name=='recovery': expected.extend((source['case_id'],f,b) for f,b in itertools.product(['crash','disk-full','lost-response','disconnect','stale-write'],['before-mutation','before-durable-commit','after-commit-before-ack']))
            else: expected.append((source['case_id'],))
        actual=[]
        for c in grouped[gid]:
            v=params[c['case_id']]
            actual.append((c['source_case_id'],v.get('users')) if name=='team' else (c['source_case_id'],v.get('injected_fault'),v.get('boundary')) if name=='recovery' else (c['source_case_id'],))
        req(Counter(actual)==Counter(expected),gid+' incomplete source-workflow measurements')
    # Verify controls independently of the editable lock.
    controls={
      'WL-M-qa':['200 independently adjudicated','balanced defect/clean','Two reviewers','resolve disagreements','clean negatives','3 reset','false-positive','0.80'],
      'WL-M-retrieval':['100 queries','40 exact/context,30 fuzzy','2 qualified translators','candidate limit10','bootstrap query pairs'],
      'WL-M-recovery':['1000 forced interruptions','minimum30 each','every durable write boundary'],
      'WL-M-cost':['100000 source words','10 projects','2 users','36 months','+/-20%','0.75'],
      'WL-M-linguistic':['held-out120','three qualified raters','same provider/model','0.70','0.1/5','VOICE_GAIN OR VOICE_CEILING','TIME_GAIN OR COST_GAIN'],
      'WL-Q01':['valid Japanese','argument','Saving drafts','gender/male/count'],
      'WL-Q02':['off→on→off','automatically','ARB','FormatJS'],
      'WL-P02':['GNU gettext','all six','scalar fallback'],
      'WL-G04':['needs-review','archived recoverably','pending','malformed'],
      'WL-T04':['two distinct','self-vote','dedicated'],
      'WL-O02':['Docker/PostgreSQL','restor','manifest'],
    }
    for gid,tokens in controls.items():
        g=by_id.get(gid,{});body=' '.join(g.get(k,'') for k in ['fixture_setup','action','observable_oracle'])
        for token in tokens: req(token.lower() in body.lower(),gid+' lost concrete control: '+token)
    for name in METRICS:
        action=by_id.get('WL-M-'+name,{}).get('action','')
        for token in ['L00/L15 before comparative outcomes','30-minute preparation','counterbalanced','10000 paired resamples','95% interval','80% power','multiplicity correction','failed runs','no debug/release mismatch']:
            req(token in action,'WL-M-'+name+' lost preregistered control: '+token)
    # Concrete correction oracles: the frozen manifest is a declarative recipe,
    # never evidence of a materialized file, native execution or human gold corpus.
    def wrapper(fmt,mid,message,locale):
        if fmt=='ICU-generic':return message
        if fmt=='ARB':
            # Independently pin native resource/metadata key bindings. The
            # internal message ID must not become a hyphenated Dart member.
            key={'nested-retain':'nestedRetain','nested-pruned':'nestedPruned'}.get(mid,mid)
            return json.dumps({'@@locale':locale,key:message,'@'+key:{'description':'keep-description'},'untouched':'KEEP'},ensure_ascii=False,sort_keys=True)
        return json.dumps({mid:{'defaultMessage':message,'description':'keep-description'},'untouched':{'defaultMessage':'KEEP','description':'keep-untouched'}},ensure_ascii=False,sort_keys=True)
    for c in grouped['WL-Q01']:
        v=params[c['case_id']]; record=copy.deepcopy(gold['icu_qa'][v['variant']]);fmt=v['format']
        if 'message_ids' in record:
            record['messages']={mid:dict(copy.deepcopy(gold['icu_messages'][mid]),source_document=wrapper(fmt,mid,gold['icu_messages'][mid]['source'],gold['icu_messages'][mid]['source_locale']),target_document=wrapper(fmt,mid,gold['icu_messages'][mid]['target'],gold['icu_messages'][mid]['target_locale'])) for mid in record['message_ids']}
        else:
            record.update(source_document=wrapper(fmt,'nested',record['source'],record['source_locale']),target_document=wrapper(fmt,'nested',record['target'],record['target_locale']),repaired_target=gold['icu_messages']['nested-retain']['target'])
        req(v.get('oracle')==record,c['case_id']+' exact ICU source/mutation/issue/runtime oracle drift')
    for c in grouped['WL-Q03']:
        v=params[c['case_id']];m=gold['icu_messages'].get(v.get('message'))
        req(m is not None,c['case_id']+' unknown ICU message')
        if not m:continue
        req(v.get('oracle')==m and c['expected_target']==m['target'] and v.get('expected_target')==m['target'],c['case_id']+' ICU exact branch/edit/runtime manifest drift')
        req(v.get('source_document')==wrapper(v['format'],v['message'],m['source'],m['source_locale']) and v.get('expected_target_document')==wrapper(v['format'],v['message'],m['target'],m['target_locale']),c['case_id']+' ICU wrapped source/target drift')
        req(v.get('initial_target_document')==wrapper(v['format'],v['message'],m['initial_target'],m['target_locale']),c['case_id']+' ICU exact initial draft drift')
    for c in grouped['WL-U01']:
        req(params[c['case_id']].get('input_vectors')==gold['input_vectors'],c['case_id']+' literal native edit/caret/undo oracle drift')
    for c in grouped['WL-F10']:
        v=params[c['case_id']];oracle=gold['properties'].get(v.get('dialect'),{});target=oracle.get('initial') if v.get('edit')=='no-op' else oracle.get('expected_edit')
        req(v.get('oracle')==oracle and c['expected_target']==target and v.get('expected_target')==target,c['case_id']+' Properties bytes/loader/continuation oracle drift')
    for token in ['name="answer"','type="System.Int32, mscorlib"','<value>42</value>','KEEP-TYPED','boxed System.Int32']:
        req(token in by_id['WL-F08']['fixture_setup'],'RESX missing actual typed resource '+token)
    for token in ['answer as System.Int32 value42','stringified42 fails']:
        req(token in by_id['WL-F08']['match_criterion'],'RESX missing typed runtime predicate '+token)
    for c in grouped['WL-M-interoperability']:
        v=params[c['case_id']]
        expected='Git-review-'+v.get('permission','') if c['source_gate_id'] in ['WL-G06','WL-G07'] else 'native-file'
        clock='create-review-action→ack+remote-manifest' if expected=='Git-review-allowed' else 'create-review-action→auth-error+zero-effect-audit' if expected=='Git-review-denied' else 'first-import→native-consumer-acceptance'
        req(v.get('handoff_kind')==expected and v.get('clock')==clock,c['case_id']+' Git/native handoff clock/denial mismatch')
    for token in ['Git-review-denied','zero remote request/commit/branch/data effects','Git-review-allowed']:
        req(token in by_id['WL-M-interoperability']['match_criterion'],'handoff missing permission-specific predicate '+token)
    for key in ['match','exceed']:
        req(by_id['WL-M-linguistic'][key+'_criterion']==gold['linguistic'][key],'linguistic predicate grouping/ceiling weakened')
    req(by_id['WL-M-linguistic']['action'].startswith(gold['linguistic']['controls']+' '),'linguistic frozen corpus/adjudication/negative controls lost')
    # Typed state graph: checking gate names alone would create a false fidelity cycle.
    typed=defaultdict(list);graph=defaultdict(set)
    fields={'for_state','branch','gate_id','required_state','case_ids'}
    for g in gates:
        gid=g['gate_id']
        try: es=json.loads(g['prerequisites_json'])
        except ValueError: errors.append(gid+' malformed typed prerequisites');es=[]
        if not isinstance(es,list): errors.append(gid+' prerequisites not list');continue
        for e in es:
            if not isinstance(e,dict) or set(e)!=fields: errors.append(gid+' invalid typed fields');continue
            if e['for_state'] not in ['matched','exceeded'] or e['required_state'] not in ['matched','exceeded'] or e['branch'] not in ['always','ceiling']: errors.append(gid+' invalid typed state');continue
            req(e['branch']=='always' or e['for_state']=='exceeded',gid+' conditional match')
            cs=e['case_ids']
            if not isinstance(cs,list) or not cs or not all(isinstance(c,str) for c in cs): errors.append(gid+' invalid prerequisite evidence list');continue
            req(len(set(cs))==len(cs),gid+' duplicate prerequisite evidence')
            req(e['gate_id'] in by_id and all(c in by_case and by_case[c]['gate_id']==e['gate_id'] for c in cs),gid+' wrong prerequisite evidence gate')
            typed[gid].append(e);graph[(gid,e['for_state'])].add((e['gate_id'],e['required_state']))
        req(len(typed[gid])==len({(e['for_state'],e['branch'],e['gate_id'],e['required_state']) for e in typed[gid]}),gid+' duplicate typed edge')
    def has(gid,target,state='matched',required='matched',branch='always',selected=None):
        selected=selected if selected is not None else [c['case_id'] for c in grouped[target]]
        return any(e['gate_id']==target and e['for_state']==state and e['required_state']==required and e['branch']==branch and set(e['case_ids'])==set(selected) for e in typed[gid])
    for g in gates:
        gid=g['gate_id']
        for dep in g['gate_dependencies'].split(';'):
            if dep!='none': req(has(gid,dep),gid+' missing complete typed implementation prerequisite '+dep)
        if g['gate_kind']=='metric': req(has(gid,gid,state='exceeded'),gid+' exceeded bypasses matched')
    cross=[('interoperability','file-correctness','matched','matched'),('file-correctness','interoperability','exceeded','exceeded'),('resources','retrieval','matched','matched'),('resources','latency','matched','matched'),('latency','retrieval','matched','matched'),('privacy','installation','exceeded','matched')]
    for consumer,target,state,required in cross: req(has('WL-M-'+consumer,'WL-M-'+target,state,required),'missing/weakened cross-metric '+consumer+'→'+target)
    subset=[c['case_id'] for c in grouped['WL-M-task-time'] if c['source_gate_id']=='WL-A02']
    req(len(subset)==9,'N-bound timed resource subset missing')
    req(has('WL-M-resource-fidelity','WL-M-task-time','exceeded','exceeded',selected=subset),'resource ceiling lacks exact exceeded timing subset')
    req(has('WL-M-retrieval','WL-M-task-time','exceeded','exceeded','ceiling',subset),'retrieval ceiling lacks typed timing evidence')
    req('0.80' not in by_id.get('WL-M-interoperability',{}).get('match_criterion',''),'interoperability match requires speed win')
    visiting=set();done=set()
    def visit(n):
        if n in visiting: errors.append('state prerequisite cycle: '+str(n));return
        if n in done:return
        visiting.add(n)
        for d in graph.get(n,()):visit(d)
        visiting.remove(n);done.add(n)
    for n in list(graph):visit(n)
    return errors

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--self-test',action='store_true');args=p.parse_args()
    data=load();errors=check(*data)
    if errors: raise SystemExit('\n'.join(errors))
    mutations=[];policy_checks=[]
    if args.self_test:
        def reject(label,mutate):
            changed=copy.deepcopy(data);mutate(changed)
            if not check(*changed):raise SystemExit('accepted invalid mutation: '+label)
            mutations.append(label)
        def gate(d,gid):return next(g for g in d[0] if g['gate_id']==gid)
        def change_case(d,gid,selector,edit):
            for c in d[2]:
                v=json.loads(c['variation_setup'])
                if c['gate_id']==gid and all(v.get(k)==value for k,value in selector.items()):
                    edit(v);c['variation_setup']=json.dumps(v,ensure_ascii=False,sort_keys=True);return
            raise AssertionError('missing self-test target '+gid+str(selector))
        def change_edge(d,consumer,target,edit):
            g=gate(d,consumer);es=json.loads(g['prerequisites_json']);e=next(e for e in es if e['gate_id']==target);edit(es,e);g['prerequisites_json']=json.dumps(es)
        reject('forged source lock',lambda d:d[4]['files'].update({'docs/competitive/weblate.md':'0'*64}))
        reject('missing original ICU ARB suffix',lambda d:d[1].__setitem__(slice(None),[m for m in d[1] if m['source_id']!='weblate-scenario-5-7']))
        for sid in ['weblate-scenario-5-6','weblate-scenario-5-7','weblate-cap-2','weblate-cap-8','weblate-cap-12','weblate-report-limits-3']:
            reject('behavior reclassified as context '+sid,lambda d,sid=sid:[m.update(relation='evidence-context') for m in d[1] if m['source_id']==sid])
        reject('wrong QA owner',lambda d:gate(d,'WL-Q01').update(primary_owner='L08'))
        reject('invented matched product',lambda d:gate(d,'WL-P01').update(current_result='matched'))
        reject('invented materialized fixture',lambda d:d[2][0].update(fixture_state='materialized'))
        reject('missing quantitative link',lambda d:gate(d,'WL-G03').update(metric_gate_ids=''))
        # Remove every core plural cell, every ICU format/defect/adapter cell,
        # every native IME cell, and every N-bound resource cell independently.
        selected={'WL-P01','WL-P02','WL-Q01','WL-Q02','WL-Q03','WL-U01','WL-A02','WL-G09','WL-G10','WL-G06','WL-G07'}
        for c in data[2]:
            if c['gate_id'] in selected:
                cid=c['case_id'];reject('missing matrix '+cid,lambda d,cid=cid:d[2].__setitem__(slice(None),[c for c in d[2] if c['case_id']!=cid]))
        permission=[c for c in data[2] if c['gate_id']=='WL-T01']
        for i,c in enumerate(permission):
            cid=c['case_id'];replacement=permission[(i+1)%len(permission)]['variation_setup']
            reject('replaced permission tuple '+cid,lambda d,cid=cid,replacement=replacement:next(c for c in d[2] if c['case_id']==cid).update(variation_setup=replacement))
        for gid in ['WL-M-resources','WL-M-team','WL-M-recovery','WL-M-cost','WL-M-qa']:
            cid=next(c['case_id'] for c in data[2] if c['gate_id']==gid)
            reject('missing measurement cell '+gid,lambda d,cid=cid:d[2].__setitem__(slice(None),[c for c in d[2] if c['case_id']!=cid]))
        reject('wrong N-bound ID',lambda d:next(c for c in d[2] if c['gate_id']=='WL-A02').update(last_id='U1000000'))
        reject('lost QA gold/adjudication',lambda d:gate(d,'WL-M-qa').update(action='Time a few ICU corrections.'))
        reject('lost cost workload',lambda d:gate(d,'WL-M-cost').update(action='Compare license prices only.'))
        reject('missing typed fidelity edge',lambda d:change_edge(d,'WL-M-file-correctness','WL-M-interoperability',lambda es,e:es.remove(e)))
        reject('untyped prerequisite state',lambda d:change_edge(d,'WL-M-file-correctness','WL-M-interoperability',lambda es,e:e.pop('required_state')))
        reject('weakened required success',lambda d:change_edge(d,'WL-M-file-correctness','WL-M-interoperability',lambda es,e:e.update(required_state='matched')))
        reject('real state cycle',lambda d:change_edge(d,'WL-M-interoperability','WL-M-file-correctness',lambda es,e:e.update(required_state='exceeded')))
        reject('unrelated timing subset',lambda d:change_edge(d,'WL-M-resource-fidelity','WL-M-task-time',lambda es,e:e.update(case_ids=[next(c['case_id'] for c in d[2] if c['gate_id']=='WL-M-task-time' and c['source_gate_id']=='WL-G01')])))
        reject('binary superiority for match',lambda d:gate(d,'WL-M-interoperability').update(match_criterion='Native handoff ratio<=0.80 required.'))
        reject('changed frozen ICU runtime gold',lambda d:d[5]['icu_messages']['offset']['vectors'][0].update(expected='invented'))
        reject('changed frozen input gold',lambda d:d[5]['input_vectors']['rtl-insert'].update(caret_scalar=0))
        reject('forged correction gold lock',lambda d:d[4].update(correction_gold_sha256='0'*64))
        for fmt in ['ICU-generic','ARB','FormatJS']:
            reject('unnamed missing-other branch '+fmt,lambda d,fmt=fmt:change_case(d,'WL-Q01',{'format':fmt,'variant':'missing-other'},lambda v:v['oracle']['issues'][0].update(branch='innermost')))
            reject('altered quoted runtime '+fmt,lambda d,fmt=fmt:change_case(d,'WL-Q01',{'format':fmt,'variant':'valid-literals'},lambda v:v['oracle']['messages']['literals']['vectors'][0].update(expected="Its Ada; name; 1 object; finished.")))
            reject('lost Japanese one removal '+fmt,lambda d,fmt=fmt:change_case(d,'WL-Q03',{'format':fmt,'message':'nested-pruned'},lambda v:v['oracle'].update(removed_paths=[])))
            reject('altered exact-number output '+fmt,lambda d,fmt=fmt:change_case(d,'WL-Q03',{'format':fmt,'message':'offset'},lambda v:v['oracle']['vectors'][0].update(expected='Ada plus -1 friends')))
            reject('altered offset selection '+fmt,lambda d,fmt=fmt:change_case(d,'WL-Q03',{'format':fmt,'message':'offset'},lambda v:v['oracle']['vectors'][2].update(selected_branch='other')))
            reject('altered ordinal output '+fmt,lambda d,fmt=fmt:change_case(d,'WL-Q03',{'format':fmt,'message':'ordinal'},lambda v:v['oracle']['vectors'][5].update(expected='Rank 11st')))
            reject('altered escaped raw target '+fmt,lambda d,fmt=fmt:change_case(d,'WL-Q03',{'format':fmt,'message':'literals'},lambda v:v['oracle'].update(target=v['oracle']['target'].replace("''finished''","finished"))))
            reject('missing exact initial ICU draft '+fmt,lambda d,fmt=fmt:change_case(d,'WL-Q03',{'format':fmt,'message':'nested-retain'},lambda v:v.pop('initial_target_document')))
            reject('changed wrapped ICU output '+fmt,lambda d,fmt=fmt:change_case(d,'WL-Q03',{'format':fmt,'message':'literals'},lambda v:v.update(expected_target_document='summary of output')))
        def invalid_arb_binding(document,mid,metadata):
            doc=json.loads(document);key={'nested-retain':'nestedRetain','nested-pruned':'nestedPruned'}[mid]
            prefix='@' if metadata else '';doc[prefix+mid]=doc.pop(prefix+key)
            return json.dumps(doc,ensure_ascii=False,sort_keys=True)
        for mid,variant in [('nested-retain','valid-nested'),('nested-pruned','valid-ja-selector-difference')]:
            for metadata in [False,True]:
                label=('metadata' if metadata else 'resource')+' identifier '+mid
                reject('Q01 invalid ARB '+label,lambda d,mid=mid,variant=variant,metadata=metadata:change_case(d,'WL-Q01',{'format':'ARB','variant':variant},lambda v:v['oracle']['messages'][mid].update(target_document=invalid_arb_binding(v['oracle']['messages'][mid]['target_document'],mid,metadata))))
                reject('Q03 invalid ARB '+label,lambda d,mid=mid,metadata=metadata:change_case(d,'WL-Q03',{'format':'ARB','message':mid},lambda v:v.update(expected_target_document=invalid_arb_binding(v['expected_target_document'],mid,metadata))))
        for name in data[5]['input_vectors']:
            for field,value in [('expected','wrong'),('caret_scalar',99),('selection_utf8',[0,0]),('undo_expected','wrong')]:
                reject('altered native '+name+' '+field,lambda d,name=name,field=field,value=value:change_case(d,'WL-U01',{},lambda v:v['input_vectors'][name].update({field:value})))
        reject('accessibility metric loses native vector',lambda d:change_case(d,'WL-M-accessibility',{},lambda v:v['input_vectors'].pop('emoji-select')))
        reject('RESX typed data downgraded to string',lambda d:gate(d,'WL-F08').update(fixture_setup=gate(d,'WL-F08')['fixture_setup'].replace('System.Int32, mscorlib','System.String, mscorlib')))
        reject('RESX native type predicate removed',lambda d:gate(d,'WL-F08').update(match_criterion=gate(d,'WL-F08')['match_criterion'].replace('answer as System.Int32 value42','answer as string42')))
        for dialect in ['utf8-reader','iso8859-1-escaped']:
            cid=next(c['case_id'] for c in data[2] if c['gate_id']=='WL-F10' and json.loads(c['variation_setup'])['dialect']==dialect)
            reject('missing Properties dialect '+dialect,lambda d,cid=cid:d[2].__setitem__(slice(None),[c for c in d[2] if c['case_id']!=cid]))
            reject('Properties continuation lost '+dialect,lambda d,dialect=dialect:change_case(d,'WL-F10',{'dialect':dialect},lambda v:v['oracle'].update(initial=v['oracle']['initial'].replace('continued=first\\\n  second','continued=firstsecond'))))
            reject('Properties wrong native loader '+dialect,lambda d,dialect=dialect:change_case(d,'WL-F10',{'dialect':dialect},lambda v:v['oracle'].update(loader='generic JSON parser')))
        for permission in ['allowed','denied']:
            reject('Git handoff uses native clock '+permission,lambda d,permission=permission:change_case(d,'WL-M-interoperability',{'permission':permission},lambda v:v.update(clock='first-import→native-consumer-acceptance')))
            reject('Git handoff mislabeled native '+permission,lambda d,permission=permission:change_case(d,'WL-M-interoperability',{'permission':permission},lambda v:v.update(handoff_kind='native-file')))
        reject('Git denial zero-effect evidence lost',lambda d:gate(d,'WL-M-interoperability').update(match_criterion=gate(d,'WL-M-interoperability')['match_criterion'].replace('zero remote request/commit/branch/data effects','native consumer output')))
        reject('linguistic cost win bypasses voice',lambda d:gate(d,'WL-M-linguistic').update(exceed_criterion='MATCH AND VOICE_GAIN AND TIME_GAIN OR COST_GAIN with upper95% CI<1'))
        reject('linguistic zero-error parity promoted',lambda d:gate(d,'WL-M-linguistic').update(exceed_criterion=gate(d,'WL-M-linguistic')['exceed_criterion'].replace('AND (TIME_GAIN OR COST_GAIN)','OR VOICE_CEILING')))
        reject('linguistic frozen human gold dropped',lambda d:gate(d,'WL-M-linguistic').update(action=gate(d,'WL-M-linguistic')['action'].replace('independently adjudicate gold before outputs and resolve disagreements','label gold after outputs')))
        reject('linguistic clean negatives dropped',lambda d:gate(d,'WL-M-linguistic').update(action=gate(d,'WL-M-linguistic')['action'].replace('including clean negatives','excluding clean negatives')))
        reject('linguistic negative control identities changed',lambda d:gate(d,'WL-M-linguistic').update(action=gate(d,'WL-M-linguistic')['action'].replace('SW001=Save (no speaker)','SW001=Come here (captain/formal)')))
        # Synthetic truth-table inputs exercise the proposed rule only. They do
        # not represent observed outputs, acceptance states or acquired gold.
        base=dict(matched=True,rival_voice_errors=10,housecat_voice_errors=7,voice_ratio=0.7,voice_ci_upper=0.95,time_ratio=0.8,time_ci_upper=0.95,cost_noninferior=True,cost_ratio=1.0,cost_ci_upper=1.1,time_noninferior=True)
        checks=[
            ('voice gain and time gain',{},True),
            ('voice gain and cost gain',dict(time_ratio=1.0,cost_ratio=0.8,cost_ci_upper=0.95),True),
            ('cost gain cannot bypass voice',dict(housecat_voice_errors=9,voice_ratio=0.9,time_ratio=1.0,cost_ratio=0.8,cost_ci_upper=0.95),False),
            ('time gain cannot bypass voice',dict(housecat_voice_errors=9,voice_ratio=0.9),False),
            ('zero voice ceiling with time gain',dict(rival_voice_errors=0,housecat_voice_errors=0,voice_ratio=None,voice_ci_upper=None),True),
            ('zero voice ceiling with cost gain',dict(rival_voice_errors=0,housecat_voice_errors=0,voice_ratio=None,voice_ci_upper=None,time_ratio=1.0,cost_ratio=0.8,cost_ci_upper=0.95),True),
            ('zero voice ceiling without measured gain',dict(rival_voice_errors=0,housecat_voice_errors=0,voice_ratio=None,voice_ci_upper=None,time_ratio=1.0),False),
            ('new errors at zero rival ceiling',dict(rival_voice_errors=0,housecat_voice_errors=1,voice_ratio=None,voice_ci_upper=None),False),
            ('matched state required',dict(matched=False),False),
            ('voice interval includes parity',dict(voice_ci_upper=1.0),False),
            ('time interval includes parity',dict(time_ci_upper=1.0),False),
            ('cost interval includes parity',dict(time_ratio=1.0,cost_ratio=0.8,cost_ci_upper=1.0),False),
            ('false voice ratio rejected',dict(housecat_voice_errors=9,voice_ratio=0.7),False),
            ('time gain cannot regress cost',dict(cost_noninferior=False),False),
            ('cost gain cannot regress time',dict(time_ratio=1.0,cost_ratio=0.8,cost_ci_upper=0.95,time_noninferior=False),False),
            ('missing timing denominator',dict(time_ratio=None),False),
            ('missing voice denominator',dict(voice_ratio=None),False),
        ]
        for label,changes,expected in checks:
            if linguistic_accepts(dict(base,**changes)) is not expected:raise SystemExit('linguistic policy truth-table failed: '+label)
            policy_checks.append(label)
    gates,mapping,cases,profiles,lock,gold=data
    print(json.dumps({'validation':'PASS: structural proposal only; independent semantic review and runtime acceptance pending','original_inventory_rows':424,'original_weblate_ids':len(lock['weblate_inventory_ids']),'gates_by_kind':dict(Counter(g['gate_kind'] for g in gates)),'declared_cases':len(cases),'profiles':len(profiles),'source_edges':len(mapping),'typed_prerequisite_edges':sum(len(json.loads(g['prerequisites_json'])) for g in gates),'unresolved_scope':lock['unresolved_scope'],'successful_observations':0,'rejected_mutation_count':len(mutations),'rejected_mutations':mutations,'linguistic_policy_check_count':len(policy_checks),'linguistic_policy_checks':policy_checks},indent=2))

if __name__=='__main__':main()
