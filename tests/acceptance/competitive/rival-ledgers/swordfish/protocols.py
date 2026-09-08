"""Literal planning manifests for corrected Swordfish jobs; no runtime observations."""
import json

LINGUISTIC_EXCEED = ('MATCH AND (VOICE_GAIN OR BOTH_ZERO_VOICE) AND (TIME_GAIN OR COST_GAIN). '
    'VOICE_GAIN: rival voice errors>0, HouseCat/rival voice-error ratio<=0.70 (>=30% fewer) and upper95% paired line-bootstrap ratioCI<1. '
    'BOTH_ZERO_VOICE: HouseCat voice errors=0 AND rival voice errors=0; equal nonzero error counts are not a ceiling. '
    'TIME_GAIN: post-edit paired operator-median time ratio<=0.80 (>=20% lower), upper95% paired operator-bootstrap ratioCI<1, and inference-cost ratio<=1 with upper95% paired cost ratioCI<=1. '
    'COST_GAIN: inference-cost ratio<=0.80 (>=20% lower), upper95% paired cost ratioCI<1, and post-edit time ratio<=1 with upper95% paired operator-bootstrap ratioCI<=1. '
    'All branches retain MATCH adequacy/fluency, critical-error, technical-quality and opposite-dimension noninferiority guards. '
    'A zero rival time/cost denominator cannot establish a gain; for opposite-dimension noninferiority, both costs exactly zero establish cost parity by complete zero-use observations. No branch allows nonzero voice parity to substitute for voice gain.')

def team_case(n, schedule):
    actors=[]
    expected={'U':{'target':'甲','revision':2}}
    for i in range(1,n+1):
        actor=f'A{i:02}'
        role='read-write' if i==1 or schedule in ['valid-read','stale-write','disconnect-retry'] else 'read-only'
        actions=[{'operation':f'{actor}-read-before','verb':'read','tu':'U','expected_target':'OLD','expected_revision':1}]
        if i==1:
            actions.append({'operation':'PUBLISH-U','verb':'write','tu':'U','expected_revision':1,'target':'甲','outcome':'applied','result_revision':2})
            if schedule=='disconnect-retry':actions.append({'operation':'PUBLISH-U','verb':'replay-after-disconnect','tu':'U','expected_revision':1,'target':'甲','outcome':'same-receipt-no-write','result_revision':2})
        else:
            tu=f'V{i:02}';expected[tu]={'target':f'OLD-{i:02}','revision':1}
            if schedule=='wrong-credentials':
                actions += [{'operation':f'{actor}-bad-auth','verb':'authenticate','credential':'INVALID-'+actor,'outcome':'denied-no-session'}, {'operation':f'{actor}-good-auth','verb':'authenticate','credential':'isolated-valid-'+actor,'outcome':'authenticated-read-only'}]
            elif schedule=='stale-write':
                actions.append({'operation':f'{actor}-stale-U','verb':'write','tu':'U','expected_revision':1,'target':f'乙-{i:02}','outcome':'conflict-no-write','result_revision':2})
            else:
                result='permission-denied-no-write' if schedule=='denied-write' else 'applied'
                actions.append({'operation':f'{actor}-write-{tu}','verb':'write','tu':tu,'expected_revision':1,'target':f'値-{i:02}','outcome':result,'result_revision':1 if schedule=='denied-write' else 2})
                if schedule!='denied-write':expected[tu]={'target':f'値-{i:02}','revision':2}
                if schedule=='disconnect-retry':actions.append({'operation':f'{actor}-write-{tu}','verb':'replay-after-disconnect','tu':tu,'expected_revision':1,'target':f'値-{i:02}','outcome':'same-receipt-no-write','result_revision':2})
        actions.append({'operation':f'{actor}-read-after','verb':'read-after-PUBLISH-U','tu':'U','expected_target':'甲','expected_revision':2})
        actors.append({'actor':actor,'role':role,'credential':'isolated-valid-'+actor,'actions':actions})
    return dict(users=n,schedule=schedule,actors=actors,initial_tus={'U':{'source':'Open valve','target':'OLD','revision':1},**{f'V{i:02}':{'source':f'Private valve {i:02}','target':f'OLD-{i:02}','revision':1} for i in range(2,n+1)}},
        ordering='All valid initial reads complete at barrier B0; then A01 publishes U; every other actor executes its challenge concurrently after that acknowledgement. Invalid-credential challenge has no session until explicit valid reauthentication. After final reads restart server and repeat all permitted reads.',
        expected_tus=expected,visibility_update={'actor':'A01','operation':'PUBLISH-U','tu':'U','target':'甲','revision':2,'observers':[f'A{i:02}' for i in range(2,n+1)],'clock_start':'server durable PUBLISH-U acknowledgement','clock_stop':'first observer render of U=甲/revision2 after explicit valid authentication','auth_delay_excluded':'wrong-credentials challenge is separate; all observers authenticate validly before this measured publication phase; replay the entire case from a clean reset for visibility measurement'},
        receipt_oracle='Exactly one successful PUBLISH-U effect; one successful own-V write only where outcome=applied. Every replay returns original receipt; denied/conflict operations have zero mutation. Compare every listed TU, actor outcome, operation ID, revision and post-restart read; never certify N from A01/A02 alone.',
        metric_conflict_phase={'reset':'fresh initial_tus; grant all listed actors read-write before clocks','actor_order':[f'A{i:02}' for i in range(1,n+1)],'steps':['all actors read U=OLD/rev1','A01 PUBLISH-U writes 甲/rev2','A02 STALE-U attempts 乙-02 at expected rev1: conflict','operator opens conflict, fetches rev2, explicitly chooses 乙-02 and submits RESOLVE-U at expected rev2','all actors read U=乙-02/rev3; restart server and read again'],'expected_tu':{'target':'乙-02','revision':3},'clock_start':'visible STALE-U conflict','clock_stop':'all actors render independently verified U=乙-02/rev3','successful_effects':['PUBLISH-U','RESOLVE-U']})

def batch_case(mode):
    inputs={'A.html':'<!doctype html><html lang="en"><head><meta charset="utf-8"></head><body><p id="a">Open valve %s</p></body></html>\n','B.html':'<!doctype html><html lang="en"><head><meta charset="utf-8"></head><body><p id="b">Keep</p></body></html>\n'}
    outputs={name:text.replace('Open valve %s','弁を開く %s').replace('>Keep<','>維持<') for name,text in inputs.items()}
    return dict(mode=mode,format='HTML UTF-8; LF; no BOM',producer='Independent UTF-8 fixture writer; pin writer script/hash and HTML schema plus native offline browser build before acquisition. Import identical bytes into Swordfish; record its exact filter/build. No fixture or installed browser is claimed acquired.',input_files=inputs,expected_native_files=outputs,
        initial_units=[{'id':'P/A.html/a','source':'Open valve %s','target':'','status':'draft','revision':1},{'id':'P/B.html/b','source':'Keep','target':'','status':'draft','revision':1}],
        memories={'selected-W':[{'id':'W1','source':'Open valve %s','target':'弁を開く %s','pair':'en-ja'},{'id':'W2','source':'Keep','target':'維持','pair':'en-ja'},{'id':'W3','source':'Open the valve %s','target':'弁を開け %s','pair':'en-ja'},{'id':'W4','source':'Keep','target':'Garder','pair':'en-fr'}],'restricted-M':[{'id':'M1','source':'Open valve %s','target':'秘文 %s','pair':'en-ja'}]},
        settings={'pair':'en-ja','pretranslate':'exact-only-empty-targets','fuzzy_enabled':False,'MT_enabled':False,'selected_memory':'W','master_read':False,'master_export':False,'confirmation':False,'learn_to_TM':False,'qa_rules':['placeholder identity and cardinality','inline-tag graph'],'qa_expected':[]},
        jobs=[{'id':'J1','action':'import both exact HTML byte strings into fresh P; bind external p IDs to durable unit IDs','expected_successful_receipts':1,'expected_created_units':2}, {'id':'J2','action':'pretranslate both empty targets from W1/W2 only; await durable acknowledgement','expected_successful_receipts':1,'expected_changed_units':2}, {'id':'J3','action':'read-only QA of current revision2 snapshots','expected_findings':[],'expected_revision_changes':0}, {'id':'J4','action':'atomic native HTML export of both files; independently compare byte outputs and offline browser DOM text','expected_successful_receipts':1,'expected_deliveries':2}, {'id':'J5a','action':'attempt restricted M export to absent restricted.tmx','outcome':'permission-denied','expected_file':'absent'}, {'id':'J5b','action':'attempt restricted M export over existing keep.tmx with bytes SENTINEL','outcome':'permission-denied','expected_bytes':'SENTINEL'}],
        interruption='After J2 durable acknowledgement and before J3, terminate/restart then replay completed J1/J2 with identical payload/IDs. Resume J3 QA, then first-run J4 export, then replay completed J4. J1/J2/J4 each retain one logical successful result; J4 never executes before J3 has produced its current-revision QA observation. For normal/restricted-export do normal sequence; restricted-export emphasizes both J5 attempts, not a vacuous pretranslation substitute.',
        expected_units=[{'id':'P/A.html/a','source':'Open valve %s','target':'弁を開く %s','status':'draft','revision':2},{'id':'P/B.html/b','source':'Keep','target':'維持','status':'draft','revision':2}],expected_total_unit_mutations=2,expected_new_TUs=0,
        receipt_manifest='Record actual public operation bindings and canonical payload hashes; J1/J2/J4 each have exactly one durable successful logical receipt and original replay result. J3 observations are readonly, not invented mutation receipts. Record per-unit before/after revisions, selected W IDs, QA snapshot/hash, both output hashes and J5 denial evidence. No duplicate IDs, writes, learning, confirmations or deliveries on retry; input bytes, original W/M data and HTML structure remain unchanged.')

def git_case(mode):
    base_src=[{'id':'A','source':'Open valve'},{'id':'B','source':'Close valve'},{'id':'D','source':'Remove'}]
    incoming_src=[{'id':'B','source':'Shut valve'},{'id':'C','source':'Check pressure'},{'id':'A','source':'Open valve'}]
    base_targets={'A':'弁を開く','B':'古いB','D':'保管'}
    local_targets={**base_targets,'A':'弁をゆっくり開く'}
    incoming_targets={'A':'弁を慎重に開く' if mode=='target-conflict' else base_targets['A'],'B':'古いB'}
    chosen='弁をゆっくり慎重に開く' if mode=='target-conflict' else local_targets['A']
    return dict(mode=mode,serialization='UTF-8 JSON, ensure_ascii=false, separators=(comma,colon), LF terminal newline; arrays preserve listed order; target object keys sorted.',
        commits={'C0':{'parents':[],'en.json':base_src,'ja.json':base_targets},'L':{'parents':['C0'],'en.json':base_src,'ja.json':local_targets},'I':{'parents':['C0'],'en.json':incoming_src,'ja.json':incoming_targets}},
        checkout='Create bare origin at C0 and two clones at C0. Local clone commits L changing A target. Incoming clone commits I independently from C0 with source update and case A target; push I to local bare origin. Record actual commit hashes and assert merge-base(L,I)=C0. Local HEAD must be L, never already I, before fetch/reconcile.',
        choice={'A':chosen,'C':'圧力を確認'},expected_conflicting_ids=['A'] if mode=='target-conflict' else [],
        expected_files={'en.json':incoming_src,'ja.json':{'A':chosen,'B':'古いB','C':'圧力を確認'}},
        expected_state={'A':{'target':chosen,'revision':3 if mode=='target-conflict' else 2,'status':'draft'},'B':{'source':'Shut valve','target':'古いB','revision':2,'status':'needs-review'},'C':{'source':'Check pressure','target':'圧力を確認','revision':2,'status':'draft'},'D':{'source':'Remove','target':'保管','prior_revision':1,'state':'recoverable-archive'}},
        action='Import C0 into fresh isolated P with A/B/D at revision1; perform the local A target edit to L through the public edit service, producing A revision2 while B/D stay revision1, and bind P to prepared local commit L. Fetch I, preview and record exact A conflict triple where required; abort once before apply and prove HEAD/files/P state equal pre-preview L. Preview again, explicitly select choice.A for the conflict before applying the approved plan under operation UPDATE-I; retain B needs-review, archive D, create C then translate C to choice.C. Commit resulting en.json/ja.json as R with parents L and I; record actual hashes. Retry exact UPDATE-I after restart and fetch same I again.',
        expected_diff_from_L={'en.json':'B source Close valve→Shut valve; C added Check pressure; D removed; order A,B,D→B,C,A','ja.json':'A local→combined only in target-conflict; B 古いB unchanged; C 圧力を確認 added; D 保管 removed from active file but recoverable in P archive'},
        abort_oracle='After preview abort: HEAD=L; index and tracked file bytes equal L; P units/targets/revisions/archive equal pre-preview snapshot; no operation receipt or R commit created.',
        retry_oracle='After R then exact retry: HEAD=R, git diff empty, R parents and output bytes unchanged; no second R commit, UPDATE-I effect, C identity/revision or archive entry; original L/I commits and conflict triple remain inspectable.')

RECOVERY_BLOCKS=[34]*10+[33]*20
LINGUISTIC_LOGIC={'all':['MATCH',{'any':['VOICE_GAIN','BOTH_ZERO_VOICE']},{'any':['TIME_GAIN','COST_GAIN']}], 'voice_gain_max_ratio':0.70,'both_zero_voice_max_errors_each':0,'time_gain_max_ratio':0.80,'cost_gain_max_ratio':0.80,'gain_upper95_CI_strict_max':1,'opposite_dimension_upper95_CI_max':1}
