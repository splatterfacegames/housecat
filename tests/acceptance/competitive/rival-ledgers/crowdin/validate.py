"""Crowdin v2.1 structural/mutation checks; never product acceptance."""
import argparse
import copy
import csv
import hashlib
import itertools
import json
from collections import Counter, defaultdict
from pathlib import Path

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[4]
ROUTES=['desktop','CLI','MCP']
OSES=['Windows','macOS','Linux']
SIZES=[1000,100000,100001,1000000,10000000]
FORMATS=['JSON','YAML','Android-XML','PO','RESX','properties','CSV','generic-script','SRT','VTT','XLIFF-1.2','generic-XML']
FROZEN_HASHES={'docs/competitive/crowdin.md':'ec7582f6bbd3e9a6fd41d69b68d8f716d404bed7170d687bd2f6fe43fbb86795','docs/competitive/requirements.csv':'6b2e5cdf58a1eddc4bdf1c2f04924f7b664878f597c777ebb38c81d6bfbb4984'}
GIT_HASHES={'docs/competitive/crowdin.md':'2134bdd0b4f8002968223f2739875683ade2194d0a7c9c4115910ea5939c57fd','docs/competitive/requirements.csv':'f8f70dc52de2120b84c73c68feaac470807c091235c8b82b3c31c816884f04a4'}
def read(path):
    with path.open(encoding='utf-8-sig',newline='') as f: return list(csv.DictReader(f))
def hash_text(s): return hashlib.sha256(s.encode()).hexdigest()
def product(**dims): return [dict(zip(dims,t)) for t in itertools.product(*dims.values())]
def canonical(v): return json.dumps(v,sort_keys=True,ensure_ascii=False)

def team_coordinates(sources):
    return [(c['case_id'],n) for c in sources for n in ([json.loads(c['variation_setup'])['users']] if 'users' in json.loads(c['variation_setup']) else [2,3,4,5,25])]

def team_matrix_complete(expected,actual):
    return Counter(expected)==Counter(actual)

# Authored independently of source-lock and builder output. Whole tuple products
# (including multiplicity) are checked; equal counts cannot replace missing cells.
MATRICES={**{'CR-F-'+f:product(adapter=ROUTES,edit_variation=['no-op','single-edit']) for f in FORMATS},
 'CR-S-formats':product(scope=['remaining-mobile-software-subtitle-formats','native-game-engine-pipelines','custom-parser-app-service']),
 'CR-F-custom':product(mode=['valid','denied-path','denied-network','malformed-output']),
 'CR-U-preserve':product(path=['single-file','batch']),
 'CR-U-changed':product(path=['single-file','batch'],approval_policy=['retain','clear']),
 'CR-U-new':product(path=['single-file','batch']),
 'CR-U-failure':product(path=['single-file','batch'],fault=['malformed','missing','disk-full','precommit-crash','postreceipt-crash']),
 'CR-U-delete-rename':product(path=['single-file','batch'],change=['delete-key','rename-key','rename-file','ambiguous-rename']),
 'CR-V-plural':product(form=list(range(6)),edit_variation=['all-six-edit','missing-form']),
 'CR-V-icu':product(select=['male','other'],plural=['=0','zero','one','two','few','many','other']),
 'CR-V-icu-extensions':product(message=['ordinal','offset'],n=[0,1,2,3,4,11,21]),
 'CR-Q-icu':product(adapter=ROUTES,defect=['missing-other','broken-brace','changed-placeholder']),
 'CR-C-tag':product(tagging=['manual','automatic'],key=['menu.open','state.open']),
 'CR-C-portable':product(key=['menu.open','state.open'],os=OSES),
 'CR-C-repair':product(layout=['stable','moved-region'],key=['menu.open','state.open']),
 'CR-C-length':product(format=FORMATS,unit=['scalar','grapheme','utf8-byte','pixel'],origin=['editor','import'],boundary=['below','at','above']),
 'CR-R-deliver':product(trigger=['manual-CLI','scheduled-sync','local-Git-hook','local-CI-action'],language=['ja','ar'],delivery=['branch','review-artifact']),
 'CR-R-repeat':product(adapter=ROUTES),
 'CR-R-recover':product(language=['ja','ar'],fault=['merge-conflict','before-import','after-export','before-push','after-ack']),
 'CR-R-api':product(adapter=ROUTES+['service'],operation=['preview','apply','invalid-schema','cancel','retry']),
 'CR-T-match':product(corpus_size=SIZES,adapter=ROUTES),
 'CR-T-policy':product(resource=['master-restricted','client-restricted','project-allowed'],adapter=ROUTES+['service','package'],operation=['read','export'],destination=['absent','sentinel']),
 'CR-T-export':product(corpus_size=SIZES,adapter=ROUTES),
 'CR-G-terms':product(format=['TBX','CSV'],language=['ja','ar']),
 'CR-N-voice':product(scope=['Ada-early','Bo-late','unassigned']),
 'CR-Q-checks':product(adapter=ROUTES,rule=['placeholder','tags','numbers','terminology','syntax'],sample=['defect','clean','disabled']),
 'CR-Q-block':product(adapter=ROUTES+['service'],transition=['save','approve','deliver'],severity=['error','warning'],profile=['standard','local-only']),
 'CR-W-roles':product(actor=['T','R','X','forged-T-as-R'],adapter=ROUTES+['service']),
 'CR-W-enterprise':product(actor=['T','R','M','U'],stage=['translate','proofread','approve'],language=['ja','ar'],adapter=ROUTES+['service'],probe=['assigned-range']),
 'CR-W-team':product(users=[2,3,4,5,25],fault=['stale-write','disconnect','revoked-role'],profile=['standard','enterprise','onprem-team']),
 'CR-O-local':product(os=OSES,adapter=ROUTES),
 'CR-O-offline-return':product(format=['PO','XLIFF'],edit_variation=['no-op','single-edit']),
 'CR-O-backup':product(adapter=ROUTES,fault=['none','corrupt-backup','disk-full','precommit-crash','postreceipt-crash']),
 'CR-O-install':product(os=OSES,path=['fresh-install','upgrade','interrupted-upgrade','rollback','uninstall-preserve-data','restore-server']),
 'CR-A-mt':product(provider=['Ollama','OpenAI-compatible'],endpoint=['loopback','LAN','selected-cloud']),
 'CR-A-failure':product(adapter=ROUTES,fault=['timeout','503','malformed','cancel','late-response']),
 'CR-E-native':product(os=OSES,popup=['open','closed'],input=['Japanese-IME','RTL','grapheme']),
 'CR-E-layout':product(os=OSES,scale=[100,150,200],theme=['light','dark','high-contrast'],layout=['1024x768','dual'],assistive=['keyboard','screen-reader']),
 'CR-J-identity':product(token=['valid','expired','revoked','wrong-project']),
 'CR-J-vendor':product(job=['discovery','assignment','handoff-return','accounting-export']),
 'CR-J-hosting':product(language=['ja','ar'],mode=['publish','rollback','denied','interrupted']),
 'CR-S-commercial':product(scope=['standard','enterprise','apps-custom-services','offline-download','SSO','marketplace-discovery-network','payments-accounting','hosting-CDN-reach','commercial-onprem-arrangements']),
 **{'CR-M-'+m:product(corpus_size=SIZES,cache_mode=['cold','warm'],query_family=['exact-context','fuzzy','software-phrase']) for m in ['retrieval','latency']},
 'CR-M-resources':product(corpus_size=SIZES,segment_count=[1000,10000,100000]),
 'CR-M-cost':[{'cost_stratum':s,'profile':p} for s,p in [('desktop-only','local-only'),('onprem-team','onprem-team'),('local-MT','local-mt'),('consented-cloud-MT','cloud-mt')]],
 **{'CR-M-'+m:product(locale=['en-ja','en-ar','en-en'],measurement=['quality','operator-correction-time']) for m in ['qa','terminology']},
 'CR-M-linguistic':product(locale=['en-ja','en-ar'],profile=['local-only','local-mt','cloud-mt']),
 'CR-M-ai':product(locale=['en-ja','en-ar'],profile=['local-only','local-mt','cloud-mt'],measurement=['post-edit-time','inference-cost'])}
ASSIGNEES={('ja','translate'):'T',('ja','proofread'):'R',('ja','approve'):'M',('ar','translate'):'U',('ar','proofread'):'M',('ar','approve'):'R'}
for language,stage,adapter,probe in itertools.product(['ja','ar'],['translate','proofread','approve'],ROUTES+['service'],['outside-range','other-project','stage-not-ready','revoked-assignment','stale-target-revision']):
    MATRICES['CR-W-enterprise'].append(dict(actor=ASSIGNEES[language,stage],stage=stage,language=language,adapter=adapter,probe=probe))
PROJECTED={'CR-W-enterprise','CR-C-length','CR-O-offline-return','CR-V-icu-extensions'}
METRICS={'task','file','handoff','recovery','qa','terminology','retrieval','latency','resources','resource','linguistic','review','software','team','automation','privacy','portability','installation','ai','ai-post-edit','accessibility','cost'}
OWNERS={'CR-F-XLIFF-1.2':'L06','CR-F-generic-XML':'L07','CR-F-custom':'L13','CR-V-plural':'L08','CR-V-icu':'L08','CR-Q-icu':'L03','CR-C-tag':'L12','CR-C-length':'L03','CR-U-preserve':'L02','CR-U-changed':'L02','CR-T-policy':'L04','CR-G-terms':'L05','CR-W-roles':'L10','CR-W-enterprise':'L10','CR-W-team':'L13','CR-R-deliver':'L13','CR-O-install':'L14','CR-E-native':'L11','CR-S-formats':'L01','CR-S-commercial':'L01','CR-J-vendor':'L10','CR-J-hosting':'L13','CR-J-identity':'L13'}
REQUIRED_SOURCE_JOBS={
 'crowdin-scenario-1-1':{'CR-U-preserve','CR-U-changed','CR-U-new'},
 'crowdin-scenario-1-2':{'CR-U-preserve','CR-U-changed','CR-U-new'},
 'crowdin-scenario-1-6':{'CR-U-failure'},'crowdin-scenario-1-7':{'CR-U-delete-rename'},
 'crowdin-scenario-2-2':{'CR-V-plural','CR-V-icu'},'crowdin-scenario-2-4':{'CR-Q-icu'},
 'crowdin-scenario-3-2':{'CR-C-tag','CR-C-portable'},'crowdin-scenario-3-3':{'CR-C-repair'},
 'crowdin-scenario-4-4':{'CR-R-recover'},'crowdin-scenario-5-2':{'CR-Q-block'},
 'crowdin-scenario-5-3':{'CR-W-roles'},'crowdin-scenario-5-4':{'CR-G-terms','CR-Q-checks','CR-Q-block'},
 'crowdin-scenario-5-7':{'CR-O-local','CR-O-backup','CR-A-mt','CR-O-install'},
 'crowdin-scenario-5-8':{'CR-N-voice'},'crowdin-scenario-5-9':{'CR-T-policy','CR-T-export','CR-O-backup'},
 'crowdin-scenario-5-11':{'CR-W-team','CR-W-enterprise','CR-R-api'},
 'crowdin-scenario-5-12':{'CR-O-offline-return'},
 'crowdin-scenario-5-14':{'CR-R-deliver','CR-R-api','CR-W-team'},
 'crowdin-scenario-5-15':{'CR-J-identity','CR-J-vendor','CR-J-hosting','CR-S-commercial'},
 'crowdin-cap-1':{'CR-F-'+f for f in FORMATS}|{'CR-F-custom','CR-S-formats'},
 'crowdin-cap-8':{'CR-W-roles','CR-W-enterprise'},'crowdin-cap-10':{'CR-C-length'}}

def check(gates,cases,profiles,mapping,lock):
    errors=[]
    def require(ok,msg):
        if not ok: errors.append(msg)
    require(lock['files']==FROZEN_HASHES,'frozen base hashes changed')
    require(lock.get('canonical_git_files')==GIT_HASHES,'canonical Git hashes changed')
    for path,expected in GIT_HASHES.items():
        require(hashlib.sha256((ROOT/path).read_bytes().replace(b'\r\n',b'\n')).hexdigest()==expected,'canonical Git content changed '+path)
    require(lock.get('base_commit')=='30bca26' and lock.get('proposal_only') is True,'proposal base/state changed')
    require(lock.get('execution_contract')==dict(routes=ROUTES,oses=OSES,tm_sizes=SIZES,formats=FORMATS,team_sizes=[2,3,4,5,25]),'locked execution scope drift')
    for path,expected in lock['files'].items():
        require(hashlib.sha256((ROOT/path).read_bytes()).hexdigest()==expected,'immutable source changed '+path)
    require(set(lock['files'])=={'docs/competitive/crowdin.md','docs/competitive/requirements.csv'},'source locks incomplete')
    inv=read(ROOT/'docs/competitive/requirements.csv')
    src={r['requirement_id']:r for r in inv if r['requirement_id'].startswith('crowdin-')}
    require(len(inv)==lock['inventory_rows']==424,'inventory size changed')
    require(sorted(src)==lock['original_inventory_ids'],'original IDs changed')
    gs={g['gate_id']:g for g in gates}; cs={c['case_id']:c for c in cases}; ps={p['applicability_id']:p for p in profiles}
    require(len(gs)==len(gates) and len(cs)==len(cases) and len(ps)==len(profiles),'duplicate identity')
    require({g['gate_id'] for g in gates if g['gate_kind']=='metric'}=={'CR-M-'+m for m in METRICS},'metric families lost')
    grouped=defaultdict(list)
    for c in cases: grouped[c['gate_id']].append(c)
    for file,rows,template in [('gates.csv',gates,'cafetran-gates.csv'),('cases.csv',cases,'cases.csv'),('applicability.csv',profiles,'applicability.csv'),('source-map.csv',mapping,'source-map.csv')]:
        fields=list(read(ROOT/'tests/acceptance/competitive/ledger-pilot'/template)[0])
        require(bool(rows) and all(list(r)==fields for r in rows),'v2.1 schema drift '+file)
    for g in gates:
        gid=g['gate_id']
        require(gid.startswith('CR-'),'invalid gate prefix')
        require(g['gate_kind'] in {'implementation','metric','scope-resolution'},'invalid kind '+gid)
        require(g['relevance']=='required','silent exclusion '+gid)
        require(g['current_result']=='unassessed' and g['dispatch_review']=='pending-L00-L15','unsupported acceptance '+gid)
        require(g['fixture_state']=='specified-not-materialized' and not any(g[k] for k in ('artifact','tested_commit','reviewer')),'invented observation '+gid)
        require(g['applicability_id'] in ps,'missing profile '+gid)
        require(g['primary_owner'] in {f'L{i:02}' for i in range(1,15)},'invalid owner '+gid)
        require(g['primary_owner'] not in g['support_owners'].split(';'),'duplicated owner '+gid)
        for f in ('user_job','fixture_setup','action','observable_oracle','match_criterion','exceed_criterion','contract_dependencies','aggregation_rule','external_blocker','rival_edition_entitlement'):
            require(len(g[f].strip())>=12,'nonconcrete field '+gid+'/'+f)
        require(bool(grouped[gid]),'no cases '+gid)
        require(any(m['gate_id']==gid for m in mapping),'no source '+gid)
        if g['gate_kind']=='metric':
            require(g['primary_owner']=='L01','metric ownership '+gid)
            require('95%' in g['exceed_criterion'],'statistical rule absent '+gid)
            for token in ['10000','80% power','30 reset trials','counterbalanced','unresolved timing denominator','Holm','same release-mode']:
                require(token in g['action'],'metric protocol lost '+gid+'/'+token)
        elif g['gate_kind']=='implementation': require(bool(g['metric_gate_ids']),'missing measurement link '+gid)
        for mid in filter(None,g['metric_gate_ids'].split(';')): require(mid in gs and gs[mid]['gate_kind']=='metric','dangling metric '+gid)
    require(len({g['action'] for g in gates})==len(gates),'generic repeated action')
    require(len({g['observable_oracle'] for g in gates})==len(gates),'generic repeated oracle')
    for gid,owner in OWNERS.items(): require(gs.get(gid,{}).get('primary_owner')==owner,'owner regression '+gid)
    for gid,pid in {'CR-W-roles':'standard','CR-W-enterprise':'enterprise','CR-W-team':'onprem-team','CR-O-local':'local-only','CR-O-offline-return':'offline-exchange','CR-A-mt':'local-mt','CR-A-failure':'cloud-mt','CR-J-vendor':'adjacent-scope','CR-J-hosting':'adjacent-scope','CR-J-identity':'adjacent-scope','CR-S-formats':'custom-service'}.items():
        require(gs.get(gid,{}).get('applicability_id')==pid,'capability edition/deployment conflated '+gid)
    require('Enterprise' in ps.get('enterprise',{}).get('entitlement_and_unknowns',''),'Enterprise entitlement missing')
    for gid in ['CR-S-formats','CR-S-commercial']: require(gs.get(gid,{}).get('gate_kind')=='scope-resolution','unknown scope removed '+gid)
    for c in cases:
        require(c['gate_id'] in gs and c['applicability_id'] in ps,'dangling case')
        require(c['current_result']=='unassessed' and c['fixture_state']=='specified-not-materialized' and not any(c[k] for k in ('artifact','tested_commit','reviewer')),'unsupported case evidence')
        try: v=json.loads(c['variation_setup']); require(isinstance(v,dict),'unbound case tuple')
        except ValueError: errors.append('invalid tuple'); continue
        if c['corpus_size']:
            try:
                n=int(c['corpus_size']); require(n in SIZES and c['late_id']==f'T{n-1:08}' and c['last_id']==f'T{n:08}' and c['expected_cardinality']==str(n),'wrong N-bound manifest')
            except ValueError: errors.append('invalid N')
        if c['source_case_id']:
            original=cs.get(c['source_case_id']); require(original is not None and original['gate_id']==c['source_gate_id'],'invalid source case')
            if original:
                require(v.get('source_parameters')==json.loads(original['variation_setup']),'inherited source parameters drift '+c['case_id'])
                for f in ('corpus_size','late_id','last_id','expected_cardinality','adapter','os','applicability_id','edit_variation','segment_count','expected_target'):
                    require(c[f]==original[f],'inherited dimension drift '+c['case_id']+'/'+f)
        elif c['gate_id']=='CR-A-mt':
            require(c['applicability_id']==('cloud-mt' if v.get('endpoint')=='selected-cloud' else 'local-mt'),'MT endpoint deployment conflated')
        elif 'profile' in v: require(c['applicability_id']==v['profile'],'case profile binding drift')
    for gid,expected in MATRICES.items():
        fields=set(expected[0])
        actual=[canonical({k:v[k] for k in fields if k in v}) if gid in PROJECTED else canonical(v) for v in (json.loads(c['variation_setup']) for c in grouped[gid])]
        require(Counter(actual)==Counter(canonical(v) for v in expected),'matrix collapsed '+gid)
    for c in grouped['CR-W-enterprise']:
        v=json.loads(c['variation_setup']);lang=v.get('language');stage=v.get('stage');probe=v.get('probe')
        if (lang,stage) not in ASSIGNEES:continue
        assigned=ASSIGNEES[lang,stage]
        before={'translate':'untranslated','proofread':'translated','approve':'proofread'}[stage]
        after={'translate':'translated','proofread':'proofread','approve':'approved'}[stage]
        if probe=='stage-not-ready':before={'translate':'approved','proofread':'untranslated','approve':'translated'}[stage]
        allowed=probe=='assigned-range' and v.get('actor')==assigned
        reasons={'outside-range':'FORBIDDEN_RANGE','other-project':'FORBIDDEN_PROJECT','stage-not-ready':'INVALID_STAGE_STATE','revoked-assignment':'STALE_ASSIGNMENT','stale-target-revision':'REVISION_CONFLICT'}
        target='開く' if lang=='ja' else 'افتح'
        nxt=({'ja':'R','ar':'M'}[lang] if stage=='translate' else {'ja':'M','ar':'R'}[lang] if stage=='proofread' else None) if allowed else None
        expect=dict(project='P2' if probe=='other-project' else 'P',unit='C' if probe=='outside-range' else 'A' if lang=='ja' else 'B',unit_ordinal=3 if probe=='outside-range' else 1 if lang=='ja' else 2,assigned_actor=assigned,assignment_revision=2 if probe=='revoked-assignment' else 1,request_assignment_revision=1,starting_state=before,actual_revision=7,request_revision=6 if probe=='stale-target-revision' else 7,operation='complete-stage',submitted_target=target,expected_decision='allow' if allowed else 'deny',expected_reason='ALLOW' if allowed else reasons.get(probe,'FORBIDDEN_ASSIGNMENT'),expected_state=after if allowed else before,expected_revision=8 if allowed else 7,expected_next_actor=nxt,expected_target=target if allowed or before!='untranslated' else '',expected_success_receipts=int(allowed))
        require(set(v)==set(expect)|{'actor','stage','language','adapter','probe'} and all(v.get(k)==val for k,val in expect.items()),'Enterprise policy/state oracle drift '+c['case_id'])
        require(c['expected_target']==expect['expected_target'],'Enterprise target column drift')
    length_gold={('scalar','below'):('👩‍💻',3,4),('scalar','at'):('👩‍💻e',4,4),('scalar','above'):('👩‍💻é',5,4),('grapheme','below'):('',0,1),('grapheme','at'):('👩‍💻',1,1),('grapheme','above'):('👩‍💻é',2,1),('utf8-byte','below'):('👩‍💻e',12,13),('utf8-byte','at'):('👩‍💻é',13,13),('utf8-byte','above'):('👩‍💻é',14,13),('pixel','below'):('',0,16),('pixel','at'):('開',16,16),('pixel','above'):('開開',32,16)}
    selectors={'JSON':('json:/menu.open','json:/state.open'),'YAML':('yaml:/menu.open','yaml:/state.open'),'Android-XML':('android:string@name=menu_open','android:string@name=state_open'),'PO':('po:msgctxt=menu.open','po:msgctxt=state.open'),'RESX':('resx:data@name=menu.open','resx:data@name=state.open'),'properties':('properties:menu.open','properties:state.open'),'CSV':('csv:id=menu.open','csv:id=state.open'),'generic-script':('script:say[1st-arg=menu.open]/2nd-arg','script:say[1st-arg=state.open]/2nd-arg'),'SRT':('srt:cue=1','srt:cue=2'),'VTT':('vtt:cue=menu.open','vtt:cue=state.open'),'XLIFF-1.2':('xliff:unit=menu.open','xliff:unit=state.open'),'generic-XML':('xml:s@id=menu.open','xml:s@id=state.open')}
    for c in grouped['CR-C-length']:
        v=json.loads(c['variation_setup']);key=(v.get('unit'),v.get('boundary'));fmt=v.get('format')
        if key not in length_gold or fmt not in selectors:continue
        target,count,limit=length_gold[key];first,second=selectors[fmt]
        require(v.get('expected_target')==c['expected_target']==target and v.get('expected_measure')==count and v.get('limit')==limit and v.get('expected_length_result')==('over-limit' if key[1]=='above' else 'within-limit'),'length boundary oracle drift '+c['case_id'])
        if key[0]=='scalar':require(len(target)==count,'scalar oracle incorrect')
        if key[0]=='utf8-byte':require(len(target.encode('utf-8'))==count,'byte oracle incorrect')
        require(v.get('unit_key')==first and v.get('other_unit_key')==second and v.get('source_payload','').count('Open')==2,'length payload/key binding drift')
        font={'family':'Noto Sans JP','file':'assets/NotoSansJP.ttf','sha256':'$FONT_SHA256','size_px':16,'weight':400,'features':[],'direction':'ltr'} if key[0]=='pixel' else None
        expected_sidecar={'schema':'housecat.context.v1','document_id':'length-fixture','source_locale':'en','target_locale':'ja','payload_file':'fixture.'+fmt,'payload_role':'source','payload_sha256':'$SOURCE_SHA256','entries':[{'unit_key':first,'source_text':'Open','note':'menu command','max_length':limit,'size_unit':key[0],'font':font},{'unit_key':second,'source_text':'Open','note':'adjective','max_length':12,'size_unit':'scalar','font':None}]}
        require(v.get('sidecar_input')==expected_sidecar,'sidecar schema/metadata drift '+c['case_id'])
    for c in grouped['CR-O-offline-return']:
        v=json.loads(c['variation_setup']);target='開く' if v.get('edit_variation')=='no-op' else '開いて'
        require(v.get('expected_target')==c['expected_target']==target and v.get('expected_other_target')=='閉じる' and v.get('expected_a_review')=='translated-unapproved' and v.get('expected_b_review')=='approved','offline action/target oracle drift')
    icu_gold={'ordinal':{0:('other','0th place'),1:('one','1st place'),2:('two','2nd place'),3:('few','3rd place'),4:('other','4th place'),11:('other','11th place'),21:('one','21st place')},'offset':{0:('=0','No one'),1:('=1','Only Ada'),2:('one','Ada and one other'),3:('other','Ada and 2 other people'),4:('other','Ada and 3 other people'),11:('other','Ada and 10 other people'),21:('other','Ada and 20 other people')}}
    icu_messages={'ordinal':'{n, selectordinal, one {#st place} two {#nd place} few {#rd place} other {#th place}}','offset':'{n, plural, offset:1 =0 {No one} =1 {Only {name}} one {{name} and one other} other {{name} and # other people}}'}
    for c in grouped['CR-V-icu-extensions']:
        v=json.loads(c['variation_setup']);message=v.get('message');n=v.get('n')
        if message not in icu_gold or n not in icu_gold[message]:continue
        branch,target=icu_gold[message][n]
        require(v.get('source_locale')=='en-US' and v.get('target_locale')=='en-GB' and v.get('name')=='Ada' and v.get('target_message')==icu_messages[message] and v.get('expected_branch')==branch and v.get('adjusted_n')==(n if message=='ordinal' else n-1) and v.get('expected_target')==c['expected_target']==target,'ICU locale/branch/render oracle drift '+c['case_id'])
    for g in gates:
        if g['gate_kind']=='metric' and g['gate_id'] not in MATRICES:
            deps=set(g['gate_dependencies'].split(';'))
            sources=[c for c in cases if c['gate_id'] in deps]
            if g['gate_id']=='CR-M-ai-post-edit':sources=[c for c in sources if json.loads(c['variation_setup']).get('measurement')=='post-edit-time']
            if g['gate_id']=='CR-M-team':
                require(deps=={'CR-R-recover','CR-W-roles','CR-W-enterprise','CR-W-team','CR-J-identity'},'team permission source scope lost')
                expected=team_coordinates(sources)
                actual=[(c['source_case_id'],json.loads(c['variation_setup']).get('users')) for c in grouped[g['gate_id']]]
                require(team_matrix_complete(expected,actual),'metric misses source tuples CR-M-team')
                continue
            else:
                expected=Counter(c['case_id'] for c in sources);actual=Counter(c['source_case_id'] for c in grouped[g['gate_id']])
            require(actual==expected,'metric misses source tuples '+g['gate_id'])
    report=(ROOT/'docs/competitive/crowdin.md').read_text(encoding='utf-8')
    footer=report[report.index('Potential advantages are conditional.'):].strip()
    require(hash_text(footer)==lock['footer_sha256'],'unheaded footer lock changed')
    require({m['source_id'] for m in mapping if m['source_kind']=='immutable-inventory'}==set(src),'source ID coverage lost')
    for m in mapping:
        require(m['gate_id'] in gs,'dangling map')
        require(m['covered_clause'] and m['covered_clause'] in m['source_excerpt'],'nonverbatim covered clause')
        require(hash_text(m['source_excerpt'])==m['source_sha256'],'source hash drift')
        require(m['relation'] in {'requirement','fixture','baseline-context','evidence-context','metric'},'invalid relation')
        if m['source_kind']=='immutable-inventory': require(m['source_id'] in src and m['source_excerpt']==src[m['source_id']]['source wording'],'inventory text drift')
        else:
            text=report if m['source_kind']=='report-context' else (ROOT/'ATTACK_PLAN.md').read_text(encoding='utf-8')
            require(m['source_excerpt'] in text,'context not in frozen source')
    for i,p in enumerate(footer.split('\n\n'),1):
        require(any(m['source_id']==f'crowdin-report-footer-{i}' and m['source_excerpt']==p for m in mapping),'full footer paragraph missing')
    for sid,needed in REQUIRED_SOURCE_JOBS.items():
        actual={m['gate_id'] for m in mapping if m['source_id']==sid and m['relation']=='requirement'}
        require(needed<=actual,'source jobs hidden/lost '+sid)
    graph=defaultdict(set); edges={}
    for g in gates:
        gid=g['gate_id']
        try: es=json.loads(g['prerequisites_json'])
        except ValueError: errors.append('malformed prerequisites'); es=[]
        if not isinstance(es,list): errors.append('prerequisites not list'); es=[]
        edges[gid]=es
        for e in es:
            if not isinstance(e,dict) or set(e)!={'for_state','branch','gate_id','required_state','case_ids'}:
                errors.append('invalid typed fields'); continue
            require(e['for_state'] in {'matched','exceeded'} and e['required_state'] in {'matched','exceeded'} and e['branch'] in {'always','ceiling'},'invalid typed state')
            require(e['branch']=='always' or e['for_state']=='exceeded','conditional match dependency')
            require(e['gate_id'] in gs,'dangling prerequisite')
            require(isinstance(e['case_ids'],list) and bool(e['case_ids']),'empty evidence subset')
            require(len(e['case_ids'])==len(set(e['case_ids'])),'duplicate evidence case')
            require(all(cid in cs and cs[cid]['gate_id']==e['gate_id'] for cid in e['case_ids']),'wrong prerequisite cases')
            graph[(gid,e['for_state'])].add((e['gate_id'],e['required_state']))
    def has(gid,target,state='matched',consumer='matched',branch='always',selected=None):
        expected=set(selected or [c['case_id'] for c in grouped[target]])
        return any(isinstance(e,dict) and e.get('gate_id')==target and e.get('for_state')==consumer and e.get('required_state')==state and e.get('branch')==branch and set(e.get('case_ids',[]))==expected for e in edges.get(gid,[]))
    for g in gates:
        for dep in g['gate_dependencies'].split(';'):
            if dep!='none': require(has(g['gate_id'],dep),'untyped/incomplete declared prerequisite '+g['gate_id'])
        if g['gate_kind']=='metric': require(has(g['gate_id'],g['gate_id'],consumer='exceeded'),'exceed bypasses match '+g['gate_id'])
    for args in [('CR-M-handoff','CR-M-file'),('CR-M-file','CR-M-handoff','exceeded','exceeded'),('CR-M-latency','CR-M-retrieval'),('CR-M-resources','CR-M-retrieval'),('CR-M-resources','CR-M-latency'),('CR-M-linguistic','CR-M-ai-post-edit','exceeded','exceeded','ceiling'),('CR-M-privacy','CR-M-installation','matched','exceeded'),('CR-M-team','CR-O-backup')]: require(has(*args),'missing required typed edge '+str(args))
    require(len(grouped['CR-M-ai-post-edit'])==6 and all(c['source_gate_id']=='CR-M-ai' and json.loads(c['variation_setup']).get('measurement')=='post-edit-time' for c in grouped['CR-M-ai-post-edit']),'post-edit evidence subset drift')
    require(gs.get('CR-M-ai-post-edit',{}).get('exceed_criterion')=='In EACH of the six post-edit-time cohorts, median paired HouseCat/rival post-edit time ratio≤0.80 and bootstrap upper95% ratio CI<1, with matched quality and inference cost noninferior. A cost-only improvement or any time ratio>0.80 cannot qualify; inference-cost cases are not evidence of post-edit superiority.','post-edit threshold weakened')
    selected=[c['case_id'] for c in grouped['CR-M-task'] if c['source_gate_id']=='CR-T-match']
    require(len(selected)==15 and has('CR-M-retrieval','CR-M-task','exceeded','exceeded','ceiling',selected),'wrong retrieval ceiling timing subset')
    require('20%' not in gs.get('CR-M-handoff',{}).get('match_criterion',''),'handoff match requires superiority')
    controls={'CR-M-qa':['200 units','100 defects','100 clean','Two independent linguists','false-positive rate≤0.02'], 'CR-M-terminology':['100 positive/negative','Two linguists','recall≥0.98'], 'CR-M-cost':['100000 source-word','10 projects','2 users','API tokens','kWh','36months','3-year','±20%'], 'CR-M-recovery':['1000 seeded','25%'], 'CR-M-linguistic':['120 lines','3 blinded','0.1/5','30%'], 'CR-T-policy':['sentinel','Owner backup'], 'CR-T-export':['Exactly N','cannot pass preservation until resolved'], 'CR-V-plural':['msgstr[0..5]','stale msgstr_N']}
    controls.update({'CR-W-enterprise':['ja/A translate=T, proofread=R, approve=M','ar/B translate=U, proofread=M, approve=R','nobody has C','policy revision2','actual7','historical receipt'], 'CR-C-length':['housecat.context.v1','payload_role=target','payload_sha256 recomputed','Fresh-project import','not an unsupported-sidecar notice','empty-target/completeness rules disabled','within0.01px'], 'CR-O-offline-return':['No-op: download','without any target or status edit','replace only A target 開く with 開いて','A remains unapproved and B remains approved'], 'CR-V-icu-extensions':['locale en-GB','name=Ada','exactly expected_branch','exactly expected_target'], 'CR-M-team':['exact source case','concurrent active client count','N-2 background clients','30 randomized schedules'], 'CR-M-linguistic':['CR-M-ai-post-edit exceeded','median paired time ratio≤0.80','inference-cost improvement alone cannot qualify']})
    for gid,tokens in controls.items():
        if gid=='CR-M-linguistic':tokens=tokens+['120 lines','3 blinded','0.1/5','30%']
        combined=' '.join(gs.get(gid,{}).values())
        for token in tokens: require(token in combined,'workload/oracle weakened '+gid+'/'+token)
    active=set(); done=set()
    def visit(n):
        if n in active: errors.append('state dependency cycle'); return
        if n in done:return
        active.add(n)
        for d in graph.get(n,set()): visit(d)
        active.remove(n);done.add(n)
    for n in list(graph): visit(n)
    return errors

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--self-test',action='store_true');args=parser.parse_args()
    data=[read(HERE/'gates.csv'),read(HERE/'cases.csv'),read(HERE/'applicability.csv'),read(HERE/'source-map.csv'),json.loads((HERE/'source-lock.json').read_text())]
    errors=check(*data)
    if errors: raise SystemExit('\n'.join(errors))
    rejected=[]
    def mutation(name,fn):
        d=copy.deepcopy(data);fn(d)
        if not check(*d): raise SystemExit('SELF-TEST ACCEPTED INVALID MUTATION: '+name)
        rejected.append(name)
    def gate(d,gid): return next(g for g in d[0] if g['gate_id']==gid)
    if args.self_test:
        # Missing and same-count replaced tuples for every authored matrix.
        for gid in MATRICES:
            mutation('remove-cell '+gid,lambda d,gid=gid:d[1].remove(next(c for c in d[1] if c['gate_id']==gid)))
            mutation('replace-tuple '+gid,lambda d,gid=gid:next(c for c in d[1] if c['gate_id']==gid).__setitem__('variation_setup','{"wrong":"tuple"}'))
        for form in range(6):
            mutation('Arabic edited form '+str(form),lambda d,f=form:d[1].remove(next(c for c in d[1] if c['gate_id']=='CR-V-plural' and json.loads(c['variation_setup'])=={'form':f,'edit_variation':'all-six-edit'})))
        for os,popup in itertools.product(OSES,['open','closed']):
            mutation('IME '+os+'/'+popup,lambda d,o=os,p=popup:d[1].remove(next(c for c in d[1] if c['gate_id']=='CR-E-native' and json.loads(c['variation_setup'])=={'os':o,'popup':p,'input':'Japanese-IME'})))
        for sid in REQUIRED_SOURCE_JOBS:
            mutation('source-job '+sid,lambda d,s=sid:d.__setitem__(3,[m for m in d[3] if not(m['source_id']==s and m['relation']=='requirement')]))
        mutation('inventory hash',lambda d:d[4]['files'].__setitem__('docs/competitive/requirements.csv','0'*64))
        mutation('source text',lambda d:d[3][0].__setitem__('source_excerpt','rewritten'))
        mutation('footer missing',lambda d:d.__setitem__(3,[m for m in d[3] if m['source_id']!='crowdin-report-footer-2']))
        mutation('unsupported result',lambda d:d[0][0].__setitem__('current_result','matched'))
        mutation('unsupported case',lambda d:d[1][0].__setitem__('artifact','made-up.json'))
        mutation('scope excluded',lambda d:gate(d,'CR-S-commercial').__setitem__('relevance','excluded'))
        mutation('Enterprise conflated',lambda d:gate(d,'CR-W-enterprise').__setitem__('applicability_id','nonexistent'))
        mutation('Enterprise weakened to standard',lambda d:gate(d,'CR-W-enterprise').__setitem__('applicability_id','standard'))
        mutation('N manifest wrong',lambda d:next(c for c in d[1] if c['gate_id']=='CR-T-export').__setitem__('expected_cardinality','100000'))
        mutation('untyped metric',lambda d:gate(d,'CR-M-file').__setitem__('prerequisites_json','[]'))
        mutation('weaken fidelity prerequisite',lambda d:gate(d,'CR-M-file').__setitem__('prerequisites_json',gate(d,'CR-M-file')['prerequisites_json'].replace('"required_state":"exceeded"','"required_state":"matched"')))
        def cycle(d):
            g=gate(d,'CR-M-handoff'); es=json.loads(g['prerequisites_json'])
            for e in es:
                if e['gate_id']=='CR-M-file': e['required_state']='exceeded'
            g['prerequisites_json']=json.dumps(es)
        mutation('real state cycle',cycle)
        mutation('ceiling wrong subset',lambda d:gate(d,'CR-M-retrieval').__setitem__('prerequisites_json',gate(d,'CR-M-retrieval')['prerequisites_json'].replace('CR-M-task-C','CR-M-file-C')))
        mutation('cost workload removed',lambda d:gate(d,'CR-M-cost').__setitem__('action',gate(d,'CR-M-cost')['action'].replace('100000 source-word','100 source-word')))
        mutation('QA gold removed',lambda d:gate(d,'CR-M-qa').__setitem__('action',gate(d,'CR-M-qa')['action'].replace('Two independent linguists','automatic judge')))
        # Exhaustively exercise the same production comparison on every bound
        # source/user coordinate, including all 96 Enterprise cells at 5 sizes.
        team_sources=[c for c in data[1] if c['gate_id'] in {'CR-R-recover','CR-W-roles','CR-W-enterprise','CR-W-team','CR-J-identity'}]
        expected_team=team_coordinates(team_sources)
        actual_team=[(c['source_case_id'],json.loads(c['variation_setup'])['users']) for c in data[1] if c['gate_id']=='CR-M-team']
        for i,coordinate in enumerate(actual_team):
            missing=actual_team[:i]+actual_team[i+1:]
            replaced=missing+[actual_team[(i+1)%len(actual_team)]]
            for label,actual in [('missing',missing),('same-count replacement',replaced)]:
                if team_matrix_complete(expected_team,actual):raise SystemExit('SELF-TEST ACCEPTED INVALID TEAM COORDINATE: '+str(coordinate))
                rejected.append('team '+label+' '+str(coordinate))
        for n in [2,3,4,5,25]:
            mutation('full team source omission '+str(n),lambda d,n=n:d[1].remove(next(c for c in d[1] if c['gate_id']=='CR-M-team' and c['source_gate_id']=='CR-W-enterprise' and json.loads(c['variation_setup'])['users']==n)))
        def alter_tuple(d,gid,field,value,predicate=lambda v:True):
            c=next(c for c in d[1] if c['gate_id']==gid and predicate(json.loads(c['variation_setup'])))
            v=json.loads(c['variation_setup']);v[field]=value;c['variation_setup']=canonical(v)
            if field=='expected_target':c['expected_target']=value
            # Propagate edits so semantic checks, not stale copies alone, must reject.
            for child in d[1]:
                if child['source_case_id']==c['case_id']:
                    cv=json.loads(child['variation_setup']);cv['source_parameters']=v;child['variation_setup']=canonical(cv)
                    if field=='expected_target':child['expected_target']=value
        for probe in ['assigned-range','outside-range','other-project','stage-not-ready','revoked-assignment','stale-target-revision']:
            mutation('Enterprise wrong decision '+probe,lambda d,p=probe:alter_tuple(d,'CR-W-enterprise','expected_decision','unsupported',lambda v:v.get('probe')==p))
        mutation('Arabic U wrong assignee',lambda d:alter_tuple(d,'CR-W-enterprise','assigned_actor','R',lambda v:v.get('language')=='ar' and v.get('stage')=='translate'))
        mutation('Enterprise missing initial state',lambda d:alter_tuple(d,'CR-W-enterprise','starting_state','unknown'))
        for unit in ['scalar','grapheme','utf8-byte','pixel']:
            for boundary in ['below','at','above']:
                mutation('length false count '+unit+'/'+boundary,lambda d,u=unit,b=boundary:alter_tuple(d,'CR-C-length','expected_measure',999,lambda v:v.get('unit')==u and v.get('boundary')==b))
        mutation('length sidecar absent',lambda d:alter_tuple(d,'CR-C-length','sidecar_input',{}))
        mutation('sidecar success removed',lambda d:gate(d,'CR-C-length').__setitem__('action',gate(d,'CR-C-length')['action'].replace('Fresh-project import','Optional import')))
        for mode in ['no-op','single-edit']:
            mutation('offline wrong edit '+mode,lambda d,m=mode:alter_tuple(d,'CR-O-offline-return','expected_target','WRONG',lambda v:v.get('edit_variation')==m))
        mutation('offline no-op edits',lambda d:gate(d,'CR-O-offline-return').__setitem__('action',gate(d,'CR-O-offline-return')['action'].replace('without any target or status edit','translate A')))
        for message,n in itertools.product(['ordinal','offset'],[0,1,2,3,4,11,21]):
            mutation('ICU wrong render '+message+'/'+str(n),lambda d,m=message,n=n:alter_tuple(d,'CR-V-icu-extensions','expected_target','WRONG',lambda v:v.get('message')==m and v.get('n')==n))
        mutation('ICU locale drift',lambda d:alter_tuple(d,'CR-V-icu-extensions','target_locale','ja'))
        def cost_only_ceiling(d):
            g=gate(d,'CR-M-linguistic');es=json.loads(g['prerequisites_json'])
            for e in es:
                if e['branch']=='ceiling':
                    e['gate_id']='CR-M-ai';e['case_ids']=[c['case_id'] for c in d[1] if c['gate_id']=='CR-M-ai' and json.loads(c['variation_setup'])['measurement']=='inference-cost']
            g['prerequisites_json']=json.dumps(es)
        mutation('linguistic cost-only ceiling',cost_only_ceiling)
        mutation('post-edit cost-only threshold',lambda d:gate(d,'CR-M-ai-post-edit').__setitem__('exceed_criterion','Inference cost≥20% lower with upper95% ratio CI<1; time noninferior.'))
        mutation('post-edit weakened time ratio',lambda d:gate(d,'CR-M-ai-post-edit').__setitem__('exceed_criterion',gate(d,'CR-M-ai-post-edit')['exceed_criterion'].replace('ratio≤0.80','ratio≤1.00')))
        mutation('post-edit wrong measurement',lambda d:alter_tuple(d,'CR-M-ai-post-edit','measurement','inference-cost'))
    print(json.dumps({'validation':'passed; structural proposal only','gates':len(data[0]),'cases':len(data[1]),'profiles':len(data[2]),'original_ids':len(data[4]['original_inventory_ids']),'source_edges':len(data[3]),'typed_edges':sum(len(json.loads(g['prerequisites_json'])) for g in data[0]),'scope_resolution':sum(g['gate_kind']=='scope-resolution' for g in data[0]),'rejected_mutations':len(rejected),'product_observations':0,'dispatch':'pending-L00-L15'}))
if __name__=='__main__':main()
