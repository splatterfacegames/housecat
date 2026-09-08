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
from decimal import Decimal
from pathlib import Path
import xml.etree.ElementTree as ET

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[4]  # rival-ledgers/smartcat is one level deeper than pilot
PILOT = ROOT / 'tests/acceptance/competitive/ledger-pilot'
OS = ['Windows','macOS','Linux']
ROUTES = ['desktop','CLI','MCP']
SIZES = ['1000','100000','100001','1000000','10000000']
SCOPES = {'SC-D09','SC-D10','SC-V04','SC-V05'}
SOURCE_FILES = ['docs/competitive/smartcat.md','docs/competitive/requirements.csv','ATTACK_PLAN.md','MATCH_PLAN.md']
METRICS = {'task-time','retrieval','latency','file-correctness','resource-fidelity','terminology','qa','linguistic','ai-benefit','recovery','team','privacy','installation','resources','accessibility','interoperability','cost'}
CORRUPTION_GOLD={
 'candidate-before-finalization':dict(artifact='B1.pending complete encrypted candidate',injection='After candidate ciphertext/tag/manifest creation but BEFORE final verification and atomic backup rename: flip the first ciphertext byte without recomputing tag/hash.',verification_order='inject -> candidate integrity/authentication verification rejects -> no finalization, no restore',expected_state='Existing valid B0.hcbak bytes unchanged; candidate not published as valid; destination D retains exact pre-run D0 manifest and target Préserver destination.'),
 'backup-before-restore-verification':dict(artifact='copied B1.hcbak encrypted backup',injection='Copy valid B0.hcbak to B1.hcbak, then flip first ciphertext byte without recomputing tag/hash BEFORE restore begins or verification reads B1.',verification_order='inject -> start restore -> integrity/authentication verification rejects -> no staging/swap/ack',expected_state='Invalid B1 refused; existing B0 and destination D retain exact pre-run D0 manifest and target Préserver destination.'),
 'backup-after-successful-restore-ack':dict(artifact='stored B1.hcbak backup only, never live destination D',injection='First copy valid B0 to B1, verify/decrypt/restore B1 into D, commit and acknowledge successful restore, and independently verify D1. ONLY THEN flip B1 first ciphertext byte without recomputing tag/hash; attempt a second restore from B1.',verification_order='valid verification -> successful restore commit/ack -> verify D1 -> inject stored-backup corruption -> second restore verification rejects',expected_state='Earlier acknowledged restore remains successful: D retains exact restored D1 manifest and target Ouvrez la porte. Subsequent invalid-backup attempt changes no destination bytes; no rollback of D1 to D0.')}
def read_csv(path):
    with path.open(encoding='utf-8-sig',newline='') as f:
        return list(csv.DictReader(f))
def sha(data):return hashlib.sha256(data).hexdigest()
def required_matrices(cases=()):
    """Expected products derived from this rival's procedures, independent of lock counts."""
    expected={}
    def matrix(gid, fields, values):expected['SC-'+gid]=(fields,Counter(values))
    for gid in ['T06','T07']:
        matrix(gid,('corpus_size','adapter'),itertools.product(SIZES,ROUTES))
    matrix('E06',('os','variation_setup'),itertools.product(OS,['Japanese IME; popup open','Japanese IME; popup closed']))
    matrix('E07',('os','variation_setup'),itertools.product(OS,['RTL','combining','emoji']))
    matrix('T08',('variation_setup',),[(' / '.join(t),) for t in itertools.product(['master-restricted','client-restricted','project-allowed'],ROUTES+['service'],['absent','preexisting'])])
    for gid in ['Q07','Q08']:
        matrix(gid,('variation_setup',),[(' / '.join(t),) for t in itertools.product(ROUTES,['interactive','bulk'],['term','tag'])])
    matrix('Q09',('variation_setup',),[(' / '.join(t),) for t in itertools.product(ROUTES,['interactive','bulk'],['term','tag','punctuation'],['warn','ignore'])])
    matrix('H02',('variation_setup',),[(' / '.join(t),) for t in itertools.product(['A','B','C','D'],['s01','s11'],['edit','approve'],ROUTES+['service'])])
    fallback_rows=[]
    for pair,failure,fallback in itertools.product(['en-fr','en-ja'],['503','timeout','refused'],['none','selected-backup']):
        primary,backup,model,initial,response=(8911,8912,'fixture-fr-v1','human-old-fr','Bonjour {name}.') if pair=='en-fr' else (8912,8911,'fixture-ja-v1','human-old-ja','こんにちは {name}。')
        fallback_rows.append((f'{pair} / {failure} / {fallback}; primary={primary}; backup={backup}; model={model}; initial={initial}; response={response}',initial if fallback=='none' else response))
    matrix('A08',('variation_setup','expected_target'),fallback_rows)
    matrix('O04',('os','variation_setup'),itertools.product(OS,['fresh','upgrade','interrupted-upgrade','restore']))
    for gid in ['D01','D03','D04','D07','D08']:
        matrix(gid,('edit_variation',),[(v,) for v in ['no-op','single-edit','translated-output']])
    for gid in ['D05','D06']:
        matrix(gid,('edit_variation',),[(v,) for v in ['no-op','single-edit']])
    matrix('D02',('variation_setup',),[(v,) for v in ['comments','tracked changes','fields','unsupported objects']])
    matrix('A06',('os','variation_setup'),itertools.product(OS,['accept a','reject b','approve unchanged c','blocking final approval']))
    for gid in ['E01','E02','E03','E04','Q01','H03']:
        matrix(gid,('os','variation_setup'),itertools.product(OS,['complete named fixture/action/oracle']))
    matrix('V02',('variation_setup',),[(v,) for v in ['offline artifact','on-prem task','conflicting return']])
    matrix('V03',('variation_setup',),[(v,) for v in ['export payable','duplicate invoice','mismatched amount','record settlement reference']])
    for gid in ['M-retrieval','M-latency']:
        matrix(gid,('corpus_size','cache_mode'),itertools.product(SIZES,['cold','warm']))
    matrix('M-resources',('corpus_size','segment_count'),itertools.product(SIZES,['1000','10000','100000']))
    for gid in ['M-terminology','M-qa']:
        matrix(gid,('variation_setup','measurement'),[(locale+' / '+measurement,measurement) for locale,measurement in itertools.product(['en-fr','en-ja','en-ar'],['quality','operator-correction-time'])])
    matrix('M-linguistic',('variation_setup','applicability_id'),[(pair+' / '+pid,pid) for pair,pid in itertools.product(['en-fr','en-ja'],['local-ai','ai'])])
    matrix('M-ai-benefit',('variation_setup','applicability_id','source_case_id'),[(c['variation_setup'],c['applicability_id'],c['case_id']) for c in cases if c['gate_id']=='SC-M-linguistic'])
    recovery_rows=[]
    boundaries={
      'SC-T02':{'*':['before-confirm-commit','after-confirm-TM-commit-before-ack','after-ack-before-navigation']},
      'SC-T04':{'*':['before-confirm-commit','after-receipt-commit-before-ack','after-replay-receipt']},
      'SC-E05':{'ordinary replace/undo':['before-batch-commit','after-batch-commit-before-ack','after-undo-commit-before-ack'],'locked b1':['before-eligible-batch-commit','after-eligible-batch-commit-before-ack','after-undo-commit-before-ack'],'stale b1':['before-revision-check','after-conflict-before-publication']},
      'SC-H06':{'simultaneous':['after-X-commit-before-ack','after-Y-conflict-before-publication','after-resolution-commit-before-ack'],'disconnect/retry':['after-X-commit-before-ack','after-Y-disconnect-before-replay','after-resolution-commit-before-ack']},
      'SC-A10':{'cancel':['before-cancel-receipt','after-cancel-before-delayed-result'],'stale human edit':['after-human-edit-commit-before-delayed-result','after-stale-rejection-before-publication'],'malformed':['before-response-parse','after-error-before-publication'],'restart retry':['before-job-receipt-commit','after-job-receipt-before-ack']},
      'SC-O03':{'*':['before-backup-finalization','before-restore-atomic-swap','after-restore-commit-before-ack']}}
    team_rows=[];accessible_rows=[]
    for c in cases:
        gid=c['gate_id'];cid=c['case_id']
        if gid in boundaries:
            bound=boundaries[gid].get(c['variation_setup'],boundaries[gid].get('*',[]))
            faults=['crash','disk-full','write-failure','disconnect','stale-response']
            for fault,boundary in itertools.product(faults,bound):recovery_rows.append((cid,json.dumps({'source_case_id':cid,'fault':fault,'boundary':boundary},sort_keys=True)))
            if gid=='SC-O03':
                for phase,details in CORRUPTION_GOLD.items():recovery_rows.append((cid,json.dumps({'source_case_id':cid,'fault':'corrupt-backup','boundary':phase,**details},ensure_ascii=False,sort_keys=True)))
        if gid in {'SC-H01','SC-H02','SC-H03','SC-H04','SC-H05','SC-H06','SC-H07','SC-A05','SC-V02'}:
            focal=c['variation_setup'].split(' / ')[0] if gid=='SC-H02' else 'M' if gid in ['SC-H01','SC-V02'] else 'C' if gid in ['SC-H03','SC-H04','SC-H05','SC-H07'] else 'A'
            counterpart='V1' if gid=='SC-V02' else 'B' if gid=='SC-H06' else 'A' if focal in ['M','C'] else 'M'
            foreground=list(dict.fromkeys([focal,counterpart]))
            for users in [2,3,4,5,25]:
                team_rows.append((cid,json.dumps({'source_case_id':cid,'users':users,'foreground_users':foreground,'background_users':[f'load{i:02}' for i in range(1,users-len(foreground)+1)],'service_actor':'R' if gid=='SC-A05' else None},sort_keys=True)))
        if gid in {'SC-E01','SC-E02','SC-E03','SC-E04','SC-E06','SC-E07','SC-Q01','SC-H03','SC-A06'}:
            for scale,theme,layout,mode in itertools.product([100,150,200],['light','dark','OS-high-contrast'],['1024x768','1920x1080'],['keyboard','screen-reader']):accessible_rows.append((cid,json.dumps({'source_case_id':cid,'scale':scale,'theme':theme,'layout':layout,'mode':mode},sort_keys=True)))
    matrix('M-recovery',('source_case_id','variation_setup'),recovery_rows)
    matrix('M-team',('source_case_id','variation_setup'),team_rows)
    matrix('M-privacy',('os','variation_setup'),itertools.product(OS,['offline','loopback','LAN','consented-cloud','disabled-cloud']))
    matrix('M-installation',('os','variation_setup'),itertools.product(OS,['fresh','upgrade','interrupted-upgrade','restore','100-hour-soak']))
    matrix('M-accessibility',('source_case_id','variation_setup'),accessible_rows)
    matrix('M-cost',('cost_stratum','applicability_id'),[('desktop-only','local'),('on-prem-team','team'),('local-MT','local-ai'),('consented-cloud-MT','ai'),('vendor-outsourcing','vendors')])
    return expected

def check(gates,mapping,cases,profiles,lock,vendor_payload,source_blobs):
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
    require(sha(json.dumps(vendor_payload,ensure_ascii=False,sort_keys=True).encode())==lock.get('vendor_payload_sha256'),'vendor authoring payload lock changed')
    require(vendor_payload.get('fixture_state')=='specified-not-materialized','vendor spec invented native materialization')
    require(vendor_payload.get('assigned_unit_count')==333 and vendor_payload.get('billable_source_words')==1000,'vendor declared workload changed')
    units=vendor_payload.get('units',[])
    expected_units=[('a1','<g id="1">Open</g> the door.','<g id="1">Ouvrez</g> la porte.'),('a2','Close the door.','Fermez la porte.')]+[(f'a{i:03}',f'Check door {i:03}.',f'Vérifiez la porte {i:03}.') for i in range(4,334)]+[('a334','Keep this door closed.','Gardez cette porte fermée.')]
    require([(u.get('unit_id'),u.get('source_xml'),u.get('returned_target_xml')) for u in units]==expected_units,'vendor complete333-unit literal payload changed')
    require(all(u.get('initial_target')=='' and u.get('expected_revision')==1 for u in units),'vendor initial revision/target changed')
    actual_words=0
    try:
        actual_words=sum(len(''.join(ET.fromstring('<source>'+u['source_xml']+'</source>').itertext()).split()) for u in units)
        require(actual_words==1000,'vendor actual XML-text source-word count is not1000')
        require(Decimal(vendor_payload['unit_rate_eur'])==Decimal('0.10') and Decimal(actual_words)*Decimal(vendor_payload['unit_rate_eur'])==Decimal(vendor_payload['invoice_amount_eur'])==Decimal('100.00'),'vendor accounting amount does not derive from actual payload')
    except (KeyError,ET.ParseError,ValueError):errors.append('invalid vendor billing/source syntax')
    require(vendor_payload.get('unassigned_unit',{}).get('unit_id')=='a3' and vendor_payload.get('unassigned_unit',{}).get('export') is False,'unassigned a3 export scope changed')
    by_id={r['gate_id']:r for r in gates};by_case={r['case_id']:r for r in cases};by_profile={r['applicability_id']:r for r in profiles}
    require(len(by_id)==len(gates) and len(by_case)==len(cases) and len(by_profile)==len(profiles),'duplicate gate/case/profile')
    expected_ids={f'SC-{prefix}{n:02}' for prefix,end in [('E',7),('T',9),('G',1),('Q',9),('H',7),('A',10),('D',10),('O',4),('V',5)] for n in range(1,end+1)} | {'SC-M-'+m for m in METRICS}
    require(set(by_id)==expected_ids,'missing/extra gate obligations')
    for rows,ref in [(gates,'cafetran-gates.csv'),(cases,'cases.csv'),(mapping,'source-map.csv'),(profiles,'applicability.csv')]:
        schema=list(read_csv(PILOT/ref)[0])
        require(all(list(r)==schema for r in rows),'v2.1 schema drift: '+ref)
    require({g['gate_id'] for g in gates if g['gate_kind']=='scope-resolution'}==SCOPES,'unresolved scope erased/reclassified')
    owners={**{f'SC-E{i:02}':'L11' for i in [1,2,3,4,6,7]},'SC-E05':'L02',**{f'SC-T{i:02}':'L04' for i in range(1,10)},'SC-G01':'L05',**{f'SC-Q{i:02}':'L03' for i in range(1,10)},**{f'SC-H{i:02}':'L10' for i in [1,3,4,5]},**{f'SC-H{i:02}':'L13' for i in [2,6,7]},**{f'SC-A{i:02}':'L12' for i in [1,2,3,4,7,8,9,10]},'SC-A05':'L10','SC-A06':'L10',**{f'SC-D{i:02}':'L07' for i in [1,2,3,4]},'SC-D05':'L06','SC-D06':'L06','SC-D07':'L08','SC-D08':'L08',**{x:'L01' for x in SCOPES},'SC-O01':'L14','SC-O02':'L12','SC-O03':'L14','SC-O04':'L14',**{f'SC-V{i:02}':'L10' for i in [1,2,3]}}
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
                for k in ['os','applicability_id','corpus_size','late_id','last_id','expected_cardinality','adapter','cache_mode','segment_count','edit_variation','expected_target','replacement_start_utf8','replacement_end_utf8']:
                    require(c[k]==orig[k],cid+' timed fixture dimension drift '+k)
        if c['gate_id'] in ['SC-V02','SC-V03']:
            expected=json.dumps(dict(payload_spec='vendor-payload-spec.json',assigned_units=333,billable_source_words=1000,unit_rate_eur='0.10',invoice_amount_eur='100.00'),sort_keys=True)
            require(c['expected_target']==expected,cid+' vendor workload/accounting observation unbound')
            if c['gate_id']=='SC-V02':require(c['expected_cardinality']=='333',cid+' vendor assignment cardinality wrong')
    for gid,(fields,expected) in required_matrices(cases).items():
        actual=Counter(tuple(c[k] for k in fields) for c in cases if c['gate_id']==gid)
        require(actual==expected,gid+' required Cartesian matrix collapsed')
    for mid in ['task-time','file-correctness','interoperability','resource-fidelity']:
        gid='SC-M-'+mid
        deps=set(by_id.get(gid,{}).get('gate_dependencies','').split(';'))
        expected=Counter(c['case_id'] for c in cases if c['gate_id'] in deps)
        actual=Counter(c['source_case_id'] for c in cases if c['gate_id']==gid)
        require(actual==expected,gid+' does not observe every declared implementation cohort')
    require(all(c['expected_target']=='日本語' for c in cases if c['gate_id']=='SC-E06'),'IME target oracle changed')
    unicode_gold={'RTL':('افتح الباب','الباب','النافذة','افتح النافذة',9,19),'combining':('Café!','é','é','Café!',3,6),'emoji':('A👩‍💻B','👩‍💻','👨‍💻','A👨‍💻B',1,12)}
    for c in cases:
        if c['gate_id']=='SC-E07':
            spec=unicode_gold.get(c['variation_setup'])
            try:data=json.loads(c['expected_target'])
            except ValueError:data={}
            if spec:
                initial,selection,replacement,edited,start,end=spec
                require(data==dict(initial=initial,selection=selection,replacement=replacement,edited=edited,undo=initial,range_utf8=[start,end]),c['case_id']+' Unicode literal/undo oracle changed')
                require(c['replacement_start_utf8']==str(start) and c['replacement_end_utf8']==str(end),c['case_id']+' Unicode selection range changed')
                require(initial.encode()[start:end].decode()==selection and (initial.encode()[:start]+replacement.encode()+initial.encode()[end:]).decode()==edited,'Unicode fixture arithmetic invalid')
    native_gold={
      'SC-D01':('word/document.xml/body/p[2]/r[1]/t',{'word/document.xml/body/p[1]/r[1]/t':'Open','word/document.xml/body/p[1]/r[2]/t':' the door.','word/document.xml/body/p[2]/r[1]/t':'Open the door.','word/document.xml/body/tbl[1]/tr[1]/tc[1]/p/r/t':'Open the door.','word/document.xml/body/p[3]/hyperlink[1]/r/t':'Manual','word/header1.xml/p/r/t':'Header','word/footer1.xml/p/r/t':'Footer'},{'word/document.xml/body/p[1]/r[1]/t':'Ouvrez','word/document.xml/body/p[1]/r[2]/t':' la porte.','word/document.xml/body/p[2]/r[1]/t':'Ouvrez la porte.','word/document.xml/body/tbl[1]/tr[1]/tc[1]/p/r/t':'Ouvrez la porte.','word/document.xml/body/p[3]/hyperlink[1]/r/t':'Manuel','word/header1.xml/p/r/t':'En-tête','word/footer1.xml/p/r/t':'Pied de page'}),
      'SC-D03':('Doors!A1',{'Doors!A1':'Open the door.','Doors!A2':'Manual','Reference!A1':'Notes'},{'Doors!A1':'Ouvrez la porte.','Doors!A2':'Manuel','Reference!A1':'Notes de référence'}),
      'SC-D04':('ppt/slides/slide1.xml/sp[@id=2]/txBody/p[1]/r[1]/t',{'ppt/slides/slide1.xml/sp[@id=2]/txBody/p[1]/r[1]/t':'Open the door.','ppt/slides/slide1.xml/sp[@id=3]/txBody/p[1]/r[1]/t':'Manual','ppt/notesSlides/notesSlide1.xml/sp[@id=3]/txBody/p[1]/r[1]/t':'Check door'},{'ppt/slides/slide1.xml/sp[@id=2]/txBody/p[1]/r[1]/t':'Ouvrez la porte.','ppt/slides/slide1.xml/sp[@id=3]/txBody/p[1]/r[1]/t':'Manuel','ppt/notesSlides/notesSlide1.xml/sp[@id=3]/txBody/p[1]/r[1]/t':'Vérifier la porte.'})}
    for c in cases:
        if c['gate_id'] in native_gold:
            selector,before,after=native_gold[c['gate_id']];expected=dict(before)
            if c['edit_variation']=='single-edit':expected[selector]=after[selector]
            if c['edit_variation']=='translated-output':expected=dict(after)
            try:actual=json.loads(c['expected_target'])
            except ValueError:actual=None
            require(actual==expected,c['case_id']+' incomplete/wrong native edit manifest')
            require(c['variation_setup']==c['edit_variation']+'; selector='+selector+'; initial='+before[selector]+'; replacement='+after[selector],c['case_id']+' wrong exact native selector/input/replacement')
    required_tokens={
        'SC-T03':['stable logical identity','old Ouvrez la porte. recoverable','rival actual version policy'],
        'SC-T04':['actor A, guard/early','no duplicate'],
        'SC-T07':['Exactly N','Unknown conversion cannot pass preservation until resolved'],
        'SC-H02':['A/s01 and B/s11','C/s01 and C/s11','forged actor fields'],
        'SC-H06':['revision1->2','op-Y1 conflicts','op-R1 commits revision2->3','initial/X/Y drafts'],
        'SC-A06':['Ouvrez un compte.','rejected b remains','final approval'],
        'SC-A08':['No-fallback visibly fails','127.0.0.1:8912','no undisclosed cloud switch'],
        'SC-D02':['tracked New/Old','DATE instruction','never count refusal'],
        'SC-V03':['EUR100','replay does not duplicate','No real money'],
        'SC-V02':['a1/a2','a3/SECRET absent','Porte locale.','computed artifact SHA256, never symbolic H1'],
        'SC-V04':['required unresolved','accounting CSV alone cannot certify'],
        'SC-V05':['unresolved required','public reach or uptime'],
    }
    for gid,tokens in required_tokens.items():
        for token in tokens:require(token in by_id.get(gid,{}).get('observable_oracle',''),gid+' lost semantic guard: '+token)
    require('s01 seed target="Texte initial." at revision1' in by_id.get('SC-H06',{}).get('fixture_setup',''),'H06 reintroduced no-op X seed')
    ai_match=by_id.get('SC-M-ai-benefit',{}).get('match_criterion','')
    ai_exceed=by_id.get('SC-M-ai-benefit',{}).get('exceed_criterion','')
    require('all30 paired cost blocks are exactly0/0' in ai_match and 'no invented ratio/CI' in ai_match and 'Positive HouseCat cost versus zero rival cost fails' in ai_match,'AI zero-cost matched guard missing')
    require('including observed all30 zero/zero cost parity without ratioCI' in ai_exceed and 'all30 rival billed costs>0' in ai_exceed,'AI zero-cost time/cost branches collapsed')
    for gid,tokens in {'SC-M-recovery':['index950','first10 blocks34','remaining20 blocks33','Resample30 paired blocks10000','not operator median'], 'SC-M-linguistic':['12 independent documents','voice error rate=','Bootstrap paired clusters10000','12 scene pairs only'], 'SC-M-ai-benefit':['median3 totals','30 paired independent full120-line','bootstrap30 block pairs10000'], 'SC-V02':['XLIFF1.2','expected revisions1','a1=<g id="1">Ouvrez</g> la porte.']}.items():
        text=by_id.get(gid,{}).get('action','')+' '+by_id.get(gid,{}).get('fixture_setup','')
        for token in tokens:require(token in text,gid+' lost reviewed procedure '+token)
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
    for consumer,target,state,required in [('SC-M-interoperability','SC-M-file-correctness','matched','matched'),('SC-M-file-correctness','SC-M-interoperability','exceeded','exceeded'),('SC-M-latency','SC-M-retrieval','matched','matched'),('SC-M-resources','SC-M-retrieval','matched','matched'),('SC-M-resources','SC-M-latency','matched','matched'),('SC-M-privacy','SC-M-installation','exceeded','matched'),('SC-M-ai-benefit','SC-M-linguistic','matched','matched'),('SC-M-linguistic','SC-M-ai-benefit','exceeded','exceeded')]:require(has(consumer,target,state,required),consumer+' weakened/missing typed cross-metric prerequisite '+target)
    require(has('SC-M-linguistic','SC-M-ai-benefit','exceeded','exceeded','ceiling'),'linguistic ceiling lacks same-corpus exceeded benefit')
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

def linguistic_predicate_example(r):
    """Pure protocol truth table using synthetic numbers, never accepts ledger results."""
    voice_gain=(r['rival_voice']>0 and r['voice_ratio']<=0.70 and r['voice_ci_upper']<1)
    ceiling=r['rival_voice']==0 and r['housecat_voice']==0
    cost_noninferior=((r['rival_cost']==0 and r['housecat_cost']==0 and r['all30_zero_pairs']) or (r['rival_cost']>0 and r['cost_ratio']<=1 and r['cost_ci_upper']<=1))
    time_gain=(r['time_ratio']<=0.80 and r['time_ci_upper']<1 and cost_noninferior)
    cost_gain=(r['rival_cost']>0 and r['cost_ratio']<=0.80 and r['cost_ci_upper']<1 and r['time_ratio']<=1 and r['time_ci_upper']<=1)
    return r['matched'] and (voice_gain or ceiling) and (time_gain or cost_gain) and r['borrowed_state']=='exceeded' and r['same_corpus_cases']

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--self-test',action='store_true');args=parser.parse_args()
    inputs=[read_csv(HERE/'gates.csv'),read_csv(HERE/'source-map.csv'),read_csv(HERE/'cases.csv'),read_csv(HERE/'applicability.csv'),json.loads((HERE/'source-lock.json').read_text(encoding='utf-8')),json.loads((HERE/'vendor-payload-spec.json').read_text(encoding='utf-8'))]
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
        reject('H06 no-op X seed restored',lambda x:change_gate(x,'SC-H06',fixture_setup=next(g['fixture_setup'] for g in x[0] if g['gate_id']=='SC-H06').replace('s01 seed target="Texte initial." at revision1','s01 seed target="Ouvrez la porte 1." at revision1')))
        for gid in ['SC-D01','SC-D03','SC-D04']:
            reject('single-edit manifest replaced by full translation '+gid,lambda x,gid=gid:next(c for c in x[2] if c['gate_id']==gid and c['edit_variation']=='single-edit').update(expected_target=next(c['expected_target'] for c in x[2] if c['gate_id']==gid and c['edit_variation']=='translated-output')))
            reject('wrong native edit selector '+gid,lambda x,gid=gid:next(c for c in x[2] if c['gate_id']==gid and c['edit_variation']=='single-edit').update(variation_setup='single-edit unspecified target'))
        for kind in ['RTL','combining','emoji']:
            reject('lost exact Unicode edit '+kind,lambda x,kind=kind:next(c for c in x[2] if c['gate_id']=='SC-E07' and c['variation_setup']==kind).update(expected_target='{}'))
        reject('en-ja incorrectly falls back to8912',lambda x:next(c for c in x[2] if c['gate_id']=='SC-A08' and c['variation_setup'].startswith('en-ja / 503 / selected-backup')).update(variation_setup='en-ja / 503 / selected-backup; primary=8912; backup=8912; model=fixture-ja-v1'))
        # Delete every small critical matrix cell; replace representative cells
        # in the larger accessibility and permissions products without changing count.
        for gid in ['SC-E06','SC-E07','SC-T06','SC-T07','SC-Q07','SC-Q08','SC-A08','SC-M-cost','SC-D02','SC-D05','SC-D06','SC-A06','SC-V02','SC-V03']:
            for c in inputs[2]:
                if c['gate_id']!=gid:continue
                cid=c['case_id']
                reject('missing matrix cell '+cid,lambda x,cid=cid:x[2].__setitem__(slice(None),[c for c in x[2] if c['case_id']!=cid]))
        for gid in ['SC-T08','SC-Q09','SC-H02','SC-O04','SC-M-retrieval','SC-M-latency','SC-M-resources','SC-M-team','SC-M-recovery','SC-M-installation','SC-M-privacy','SC-M-accessibility']:
            rows=[c for c in inputs[2] if c['gate_id']==gid]
            # every actual permission tuple and every OS input stratum; large
            # accessible product sampled at both ends and all twelve mode/layout strata.
            selected=rows if gid in {'SC-T08','SC-Q09','SC-H02'} else rows[::max(1,len(rows)//12)]
            fields=required_matrices(inputs[2])[gid][0]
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
        reject('missing3-user permission coverage',lambda x:x[2].__setitem__(slice(None),[c for c in x[2] if not(c['gate_id']=='SC-M-team' and json.loads(c['variation_setup'])['users']==3 and c['source_gate_id']=='SC-H02')]))
        reject('missing4-user vendor coverage',lambda x:x[2].__setitem__(slice(None),[c for c in x[2] if not(c['gate_id']=='SC-M-team' and json.loads(c['variation_setup'])['users']==4 and c['source_gate_id']=='SC-V02')]))
        reject('lost active-background user roster',lambda x:next(c for c in x[2] if c['gate_id']=='SC-M-team').update(variation_setup='{"users":2}'))
        reject('collapsed recovery write boundary',lambda x:next(c for c in x[2] if c['gate_id']=='SC-M-recovery').update(variation_setup='{"fault":"crash"}'))
        reject('operator median substituted for recovery p95',lambda x:change_gate(x,'SC-M-recovery',action='Use HUMAN medians of three recovery times.'))
        reject('high contrast absent',lambda x:x[2].__setitem__(slice(None),[c for c in x[2] if not(c['gate_id']=='SC-M-accessibility' and json.loads(c['variation_setup'])['theme']=='OS-high-contrast')]))
        reject('IME popup closed accessibility removed',lambda x:x[2].__setitem__(slice(None),[c for c in x[2] if not(c['gate_id']=='SC-M-accessibility' and c['source_gate_id']=='SC-E06' and next(o['variation_setup'] for o in x[2] if o['case_id']==c['source_case_id'])=='Japanese IME; popup closed')]))
        reject('symbolic vendor artifact substitutes for payload',lambda x:change_gate(x,'SC-V02',fixture_setup='Vendor returns H1. All metadata retained.'))
        reject('cost-only linguistic win wording',lambda x:change_gate(x,'SC-M-linguistic',exceed_criterion='Voice improves30% plus time or cost improves20%.'))
        reject('linguistic ceiling loses borrowed benefit',lambda x:change_edge(x,'SC-M-linguistic','SC-M-ai-benefit',lambda es,e:es.__setitem__(slice(None),[v for v in es if v['gate_id']!='SC-M-ai-benefit'])))
        reject('linguistic matched evidence replaces exceeded benefit',lambda x:change_edge(x,'SC-M-linguistic','SC-M-ai-benefit',lambda es,e:e.update(required_state='matched')))
        example=dict(matched=True,rival_voice=10,housecat_voice=6,voice_ratio=.6,voice_ci_upper=.8,time_ratio=.75,time_ci_upper=.9,cost_ratio=.95,cost_ci_upper=1,rival_cost=100,housecat_cost=95,all30_zero_pairs=False,borrowed_state='exceeded',same_corpus_cases=True)
        assert linguistic_predicate_example(example),'valid synthetic predicate example failed'
        assert linguistic_predicate_example(example|dict(rival_cost=0,housecat_cost=0,all30_zero_pairs=True,cost_ratio=None,cost_ci_upper=None)),'zero/zero cost parity incorrectly blocked valid time gain'
        bad_examples={
          'cost-only with unchanged positive voice errors':dict(housecat_voice=10,voice_ratio=1,voice_ci_upper=1.2,cost_ratio=.7,cost_ci_upper=.9,time_ratio=1,time_ci_upper=1),
          'voice gain alone':dict(time_ratio=1,time_ci_upper=1,cost_ratio=1,cost_ci_upper=1),
          'zero-zero ceiling alone':dict(rival_voice=0,housecat_voice=0,time_ratio=1,time_ci_upper=1,cost_ratio=1,cost_ci_upper=1),
          'ceiling18percent benefit below20':dict(rival_voice=0,housecat_voice=0,time_ratio=.82,time_ci_upper=.9),
          'ceiling benefitCI crosses1':dict(rival_voice=0,housecat_voice=0,time_ci_upper=1.01),
          'ceiling introduced voice error':dict(rival_voice=0,housecat_voice=1),
          'borrowed matched instead of exceeded':dict(borrowed_state='matched'),
          'unrelated corpus benefit':dict(same_corpus_cases=False),
          'positive cost versus zero rival':dict(rival_cost=0,housecat_cost=1,all30_zero_pairs=False,cost_ratio=0,cost_ci_upper=0),
          'zero cost fabricated cost-only win':dict(rival_cost=0,housecat_cost=0,all30_zero_pairs=True,cost_ratio=0,cost_ci_upper=0,time_ratio=1,time_ci_upper=1),
          'missing thirty zero-cost observations':dict(rival_cost=0,housecat_cost=0,all30_zero_pairs=False,cost_ratio=None,cost_ci_upper=None)}
        for label,patch in bad_examples.items():
            if linguistic_predicate_example(example|patch):raise SystemExit('invalid synthetic linguistic predicate accepted: '+label)
            mutations.append('synthetic predicate rejected: '+label)
        reject('H07 roster omits returning reviewer C',lambda x:next(c for c in x[2] if c['gate_id']=='SC-M-team' and c['source_gate_id']=='SC-H07').update(variation_setup=next(c['variation_setup'] for c in x[2] if c['gate_id']=='SC-M-team' and c['source_gate_id']=='SC-H07').replace('["C", "A"]','["A", "M"]')))
        for phase in CORRUPTION_GOLD:
            reject('corruption order/state weakened '+phase,lambda x,phase=phase:next(c for c in x[2] if c['gate_id']=='SC-M-recovery' and json.loads(c['variation_setup']).get('boundary')==phase).update(variation_setup=json.dumps({'fault':'corrupt-backup','boundary':phase,'expected_state':'restore always succeeds'})))
        reject('zero-cost match improperly demands ratio',lambda x:change_gate(x,'SC-M-ai-benefit',match_criterion='Require a defined cost ratio and95% ratioCI for every case, even0/0.'))
        def vendor_mutation(x,mutate):
            mutate(x[5]);x[4]['vendor_payload_sha256']=sha(json.dumps(x[5],ensure_ascii=False,sort_keys=True).encode())
        reject('six-word payload billed as1000',lambda x:vendor_mutation(x,lambda p:p.update(units=p['units'][:2])))
        reject('omitted four-word final source unit',lambda x:vendor_mutation(x,lambda p:p['units'].pop()))
        reject('actual source word count changed',lambda x:vendor_mutation(x,lambda p:p['units'][2].update(source_xml='Check the door 004.')))
        reject('payable amount ignores payload count',lambda x:vendor_mutation(x,lambda p:p.update(invoice_amount_eur='120.00')))
        reject('unassigned a3 billed/exported',lambda x:vendor_mutation(x,lambda p:p['units'][2].update(unit_id='a3')))
    gates,mapping,cases,profiles,_,vendor_payload=inputs
    print(json.dumps(dict(validation='PASS: structure only; semantic reconciliation and runtime acceptance pending',original_inventory_rows=424,original_smartcat_source_ids=len({m['source_id'] for m in mapping if m['source_kind']=='immutable-inventory'}),gates_by_kind=dict(Counter(g['gate_kind'] for g in gates)),declared_cases=len(cases),profiles=len(profiles),source_map_edges=len(mapping),typed_prerequisite_edges=sum(len(json.loads(g['prerequisites_json'])) for g in gates),unresolved_scope=sorted(SCOPES),successful_observations=0,rejected_mutation_count=len(mutations)),indent=2))
if __name__=='__main__':main()
