"""Specified oracle data for Weblate review corrections; no acquired/runtime evidence."""
import copy
import json

SOURCE_NESTED = '{gender, select, male {{count, plural, one {He has one file} other {He has # files}}} female {{count, plural, one {She has one file} other {She has # files}}} other {{count, plural, one {They have one file} other {They have # files}}}}'
TARGET_NESTED = '{gender, select, male {{count, plural, one {彼は1個だけ} other {彼は#個}}} female {{count, plural, one {彼女は1個だけ} other {彼女は#個}}} other {{count, plural, one {1個だけ} other {#個}}}}'
TARGET_PRUNED = '{gender, select, male {{count, plural, other {彼は#個}}} female {{count, plural, other {彼女は#個}}} other {{count, plural, other {#個}}}}'
ICU_MESSAGES = {
    'nested-retain': dict(source_locale='en',target_locale='ja',source=SOURCE_NESTED,target=TARGET_NESTED,
        leaves={f'gender/{gender}/count/{branch}': text for gender, one, other in [('male','彼は1個だけ','彼は#個'),('female','彼女は1個だけ','彼女は#個'),('other','1個だけ','#個')] for branch,text in [('one',one),('other',other)]},
        removed_paths=[],vectors=[dict(arguments=dict(gender=g,count=n),expected=prefix+str(n)+'個') for g,prefix in [('male','彼は'),('female','彼女は'),('other','')] for n in [0,1,2,11]],
        note='Target locale ja selects other for every tested count. Retained one leaves are verified exactly in the exported AST, not falsely claimed to execute under Japanese rules.'),
    'nested-pruned': dict(source_locale='en',target_locale='ja',source=SOURCE_NESTED,target=TARGET_PRUNED,
        leaves={'gender/male/count/other':'彼は#個','gender/female/count/other':'彼女は#個','gender/other/count/other':'#個'},
        removed_paths=['gender/male/count/one','gender/female/count/one','gender/other/count/one'],
        vectors=[dict(arguments=dict(gender=g,count=n),expected=prefix+str(n)+'個') for g,prefix in [('male','彼は'),('female','彼女は'),('other','')] for n in [0,1,2,11]],
        note='Explicitly remove exactly the three one selectors with the variant editor after editing their values. The exported target has three leaves, and source remains six leaves. No completeness error for valid ja selector differences.'),
    'offset': dict(source_locale='en',target_locale='en',
        source='{n, plural, offset:1 =0 {Nobody} =1 {Only {name}} one {{name} and one other} other {{name} and # others}}',
        target='{n, plural, offset:1 =0 {Nobody remains} =1 {Only {name} remains} one {{name} plus one friend} other {{name} plus # friends}}',
        leaves={'n/=0':'Nobody remains','n/=1':'Only {name} remains','n/one':'{name} plus one friend','n/other':'{name} plus # friends'},removed_paths=[],
        vectors=[dict(arguments=dict(n=n,name='Ada'),expected=e,selected_branch=b,adjusted_number=n-1) for n,b,e in [(0,'=0','Nobody remains'),(1,'=1','Only Ada remains'),(2,'one','Ada plus one friend'),(3,'other','Ada plus 2 friends'),(4,'other','Ada plus 3 friends'),(11,'other','Ada plus 10 friends'),(21,'other','Ada plus 20 friends')]],
        note='An en→en controlled rewording checks offset semantics independently of translation quality. Exact =0/=1 selection precedes offset-adjusted plural category; # renders n-1.'),
    'ordinal': dict(source_locale='en',target_locale='en',
        source='{rank, selectordinal, one {#st} two {#nd} few {#rd} other {#th}}',
        target='{rank, selectordinal, one {Rank #st} two {Rank #nd} few {Rank #rd} other {Rank #th}}',
        leaves={'rank/one':'Rank #st','rank/two':'Rank #nd','rank/few':'Rank #rd','rank/other':'Rank #th'},removed_paths=[],
        vectors=[dict(arguments=dict(rank=n),expected='Rank '+str(n)+suffix,selected_branch=b) for n,b,suffix in [(0,'other','th'),(1,'one','st'),(2,'two','nd'),(3,'few','rd'),(4,'other','th'),(11,'other','th'),(12,'other','th'),(13,'other','th'),(21,'one','st'),(22,'two','nd'),(23,'few','rd')]],
        note='English ordinal control; target locale is explicitly en. Never apply these expected suffix/category vectors to Japanese or Arabic.'),
    'literals': dict(source_locale='en',target_locale='en',
        source="You're {name}; '{'name'}'; {n, plural, one {'#' item} other {'#' items, actual #}}; ''done''.",
        target="It's {name}; '{'name'}'; {n, plural, one {'#' object} other {'#' objects, actual #}}; ''finished''.",
        leaves={'text/0':"It's ",'name':'{name}','text/1':"; '{'name'}'; ",'n/one':"'#' object",'n/other':"'#' objects, actual #",'text/2':"; ''finished''."},removed_paths=[],
        vectors=[dict(arguments=dict(name='Ada',n=1),expected="It's Ada; {name}; # object; 'finished'."),dict(arguments=dict(name='Ada',n=2),expected="It's Ada; {name}; # objects, actual 2; 'finished'.")],
        note='Pin ICU apostrophe-friendly message syntax in both products. Ordinary apostrophe in It\'s is literal; quoted braces produce literal {name}; quoted # stays # inside plural; doubled apostrophes render single apostrophes. Source and exported target raw code points must match exactly.')
}

# Exact editable draft before applying the named final leaf manifest. These are
# authored inputs, not translations acquired from either product.
for mid in ['nested-retain','nested-pruned']:
    ICU_MESSAGES[mid]['initial_target']='{gender, select, male {{count, plural, one {OLD} other {OLD #}}} female {{count, plural, one {OLD} other {OLD #}}} other {{count, plural, one {OLD} other {OLD #}}}}'
ICU_MESSAGES['offset']['initial_target']='{n, plural, offset:1 =0 {OLD} =1 {OLD {name}} one {{name} OLD} other {{name} OLD #}}'
ICU_MESSAGES['ordinal']['initial_target']='{rank, selectordinal, one {OLD #} two {OLD #} few {OLD #} other {OLD #}}'
ICU_MESSAGES['literals']['initial_target']="OLD {name}; '{'name'}'; {n, plural, one {'#' OLD} other {'#' OLD, actual #}}; ''OLD''."

def issue(code, branch, argument, text, anchor):
    start=text.index(anchor) if anchor else len(text)
    return dict(code=code,branch=branch,argument=argument,span_unit='Unicode-scalar',anchor_start=start,anchor_end=start+len(anchor),anchor=anchor)

missing=TARGET_NESTED.replace(' other {彼は#個}','',1)
type_changed=TARGET_NESTED.replace('count, plural','count, select',1)
unbalanced=TARGET_NESTED[:-1]
no_count='{gender, select, male {彼} female {彼女} other {その人}}'
extra=TARGET_NESTED+'{secret}'
ICU_QA={
 'valid-nested':dict(message_ids=['nested-retain'],issues=[]),
 'valid-ja-selector-difference':dict(message_ids=['nested-pruned'],issues=[]),
 'valid-offset-ordinal':dict(message_ids=['offset','ordinal'],issues=[]),
 'valid-literals':dict(message_ids=['literals'],issues=[]),
 'missing-other':dict(source=SOURCE_NESTED,target=missing,source_locale='en',target_locale='ja',issues=[issue('ICU_MISSING_OTHER','gender/male/count','count',missing,'{count, plural, one {彼は1個だけ}}')]),
 'argument-type-change':dict(source=SOURCE_NESTED,target=type_changed,source_locale='en',target_locale='ja',issues=[issue('ICU_ARGUMENT_TYPE','gender/male/count','count',type_changed,'count, select')]),
 'unbalanced-brace':dict(source=SOURCE_NESTED,target=unbalanced,source_locale='en',target_locale='ja',issues=[issue('ICU_UNBALANCED_BRACE','gender','gender',unbalanced,'')]),
 'placeholder-missing':dict(source=SOURCE_NESTED,target=no_count,source_locale='en',target_locale='ja',issues=[issue('ICU_ARGUMENT_MISSING','root','count',no_count,no_count)]),
 'placeholder-extra':dict(source=SOURCE_NESTED,target=extra,source_locale='en',target_locale='ja',issues=[issue('ICU_ARGUMENT_EXTRA','root/secret','secret',extra,'{secret}')]),
}

# Offsets always refer to logical Unicode scalar positions before the operation,
# independent of RTL visual ordering. UTF8 coordinates are also explicit.
INPUT_VECTORS={
 'ime':dict(initial='前後',selection_scalar=[1,1],selection_utf8=[3,3],action='Use actual OS Japanese IME: type nihongo, select 日本語, Enter commits composition once.',expected='前日本語後',caret_scalar=4,caret_utf8=12,undo_expected='前後'),
 'rtl-insert':dict(initial='افتح A12',selection_scalar=[4,4],selection_utf8=[8,8],action='Place logical caret after ح and insert !; do not infer position from visual left/right.',expected='افتح! A12',caret_scalar=5,caret_utf8=9,undo_expected='افتح A12'),
 'rtl-replace':dict(initial='افتح A12',selection_scalar=[5,8],selection_utf8=[9,12],action='Select exactly logical A12, replace with B34, then undo.',expected='افتح B34',caret_scalar=8,caret_utf8=12,undo_expected='افتح A12'),
 'combining-delete':dict(initial='Ae\u0301B',selection_scalar=[3,3],selection_utf8=[4,4],action='At logical caret after combining acute, press Backspace once; delete the complete e+U+0301 grapheme.',expected='AB',caret_scalar=1,caret_utf8=1,undo_expected='Ae\u0301B'),
 'combining-select':dict(initial='Ae\u0301B',selection_scalar=[1,3],selection_utf8=[1,4],action='Select complete e+U+0301, replace with X, then undo; source remains decomposed, not normalized.',expected='AXB',caret_scalar=2,caret_utf8=2,undo_expected='Ae\u0301B'),
 'emoji-delete':dict(initial='A👩\u200d💻B',selection_scalar=[4,4],selection_utf8=[12,12],action='At logical caret after laptop, press Backspace once; delete complete woman+ZWJ+laptop grapheme.',expected='AB',caret_scalar=1,caret_utf8=1,undo_expected='A👩\u200d💻B'),
 'emoji-select':dict(initial='A👩\u200d💻B',selection_scalar=[1,4],selection_utf8=[1,12],action='Select complete woman+ZWJ+laptop, replace with X, then undo.',expected='AXB',caret_scalar=2,caret_utf8=2,undo_expected='A👩\u200d💻B'),
}

RESX_TYPED={'name':'answer','xml_type':'System.Int32, mscorlib','value_text':'42','runtime_type':'System.Int32','runtime_value':42}
PROPERTIES={
 'utf8-reader':dict(encoding='UTF-8',loader='Properties.load(Reader) with explicit StandardCharsets.UTF_8; native producer/JDK build pinned',initial='# Greeting\nhello=Hello {0}\nkeep=日本語\npath=C:\\\\tmp\ncontinued=first\\\n  second\n',expected_edit='# Greeting\nhello=こんにちは {0}\nkeep=日本語\npath=C:\\\\tmp\ncontinued=first\\\n  second\n'),
 'iso8859-1-escaped':dict(encoding='ISO-8859-1 with Java Unicode escapes',loader='Properties.load(InputStream); native producer/JDK build pinned',initial='# Greeting\nhello=Hello {0}\nkeep=\\u65e5\\u672c\\u8a9e\npath=C:\\\\tmp\ncontinued=first\\\n  second\n',expected_edit='# Greeting\nhello=\\u3053\\u3093\\u306b\\u3061\\u306f {0}\nkeep=\\u65e5\\u672c\\u8a9e\npath=C:\\\\tmp\ncontinued=first\\\n  second\n')
}
for p in PROPERTIES.values():
    p['expected_values']={'hello':'こんにちは {0}','keep':'日本語','path':'C:\\tmp','continued':'firstsecond'}

LINGUISTIC_MATCH='Adequacy/fluency non-inferior with margin<=0.1/5, zero critical errors, no general software-quality regression; full blinded adjudication, provider sameness and cancellation/provenance controls observed. All frozen gold controls and every language/profile cohort are mandatory.'
LINGUISTIC_EXCEED='Require MATCH AND (VOICE_GAIN OR VOICE_CEILING) AND (TIME_GAIN OR COST_GAIN), separately for every language/profile stratum. VOICE_GAIN requires rival voice-error count>0, HouseCat/rival voice-error ratio<=0.70 and upper95% ratioCI<1. VOICE_CEILING requires observed rival=0 AND HouseCat=0 voice errors; it supplies parity only. TIME_GAIN requires post-edit-time ratio<=0.80 and upper95% ratioCI<1 with inference cost non-inferior. COST_GAIN requires inference-cost ratio<=0.80 and upper95% ratioCI<1 with post-edit time non-inferior. Thus a cost-only win cannot waive voice improvement when rival errors>0; at the zero-error ceiling a separate measured time or cost advantage remains mandatory. Retain all adequacy, fluency, critical-error and correctness guardrails. Zero/unresolved denominators never become ratios or infinite gains.'
LINGUISTIC_CONTROLS='Freeze a rights-cleared held-out120-line corpus per en-ja and en-ar pair before either product output: IDs SW001..SW060 software/technical; DF001..DF030 formal dialogue; DC001..DC030 casual dialogue. Every record has source, key, speaker, explicit human-assigned phase, terms, permitted lexical variants, adequacy/fluency anchors and voice-error rubric. Include negative controls SW001=Save (no speaker), DF001=Come here (captain/formal), DC001=Come here (child/casual): voice penalties require evidence from the assigned rubric, never automatic punishment for source identity. Source strings for SW002..SW060/DF002..DF030/DC002..DC030 and all adjudicated reference annotations are pending independent acquisition; this proposal is not an acquired human gold corpus. L01 records full corpus and rubric hashes; three qualified raters per pair independently adjudicate gold before outputs and resolve disagreements; blinded raters assess randomized anonymous outputs without changing gold. Freeze same provider/model/prompt/glossary/context/temperature/budget and destination within each local/cloud/voice stratum; absent same-model access stays unresolved. 12 qualified translators per pair post-edit every item including clean negatives in3 reset runs, counterbalanced order, from presentation to final accepted correction; record residual/introduced errors, seconds, tokens and actual inference cost. Sum all120 item times and costs per operator/run, then take per-operator median across3 runs; bootstrap operators for time/cost and paired dialogue items for voice-error counts, retaining matched/zero denominators explicitly. Never discard clean negatives, rejected outputs, failures or a language/profile cohort. Freeze sample expansion for power before comparative results.'

def linguistic_accepts(x):
    """Pure proposed acceptance truth table, not a product/rival measurement."""
    voice=(x['rival_voice_errors']>0 and x['voice_ratio'] is not None and x['voice_ratio']==x['housecat_voice_errors']/x['rival_voice_errors'] and x['voice_ratio']<=0.70 and x['voice_ci_upper'] is not None and x['voice_ci_upper']<1) or (x['rival_voice_errors']==0 and x['housecat_voice_errors']==0)
    time=x['time_ratio'] is not None and x['time_ratio']<=0.80 and x['time_ci_upper'] is not None and x['time_ci_upper']<1 and x['cost_noninferior']
    cost=x['cost_ratio'] is not None and x['cost_ratio']<=0.80 and x['cost_ci_upper'] is not None and x['cost_ci_upper']<1 and x['time_noninferior']
    return bool(x['matched'] and voice and (time or cost))

def gold():
    return dict(state='specified-not-materialized',purpose='Frozen declarative oracle/measurement rules only; no acquired fixture, linguistic gold annotations or comparative outcomes.',icu_messages=ICU_MESSAGES,icu_qa=ICU_QA,input_vectors=INPUT_VECTORS,resx_typed=RESX_TYPED,properties=PROPERTIES,linguistic=dict(match=LINGUISTIC_MATCH,exceed=LINGUISTIC_EXCEED,controls=LINGUISTIC_CONTROLS))

def wrapped(fmt, mid, message, locale):
    if fmt=='ICU-generic':return message
    if fmt=='ARB':
        # Internal fixture IDs remain stable; Flutter resource identifiers and
        # their metadata companions use the explicit consumer-safe binding.
        key={'nested-retain':'nestedRetain','nested-pruned':'nestedPruned'}.get(mid,mid)
        return json.dumps({'@@locale':locale,key:message,'@'+key:{'description':'keep-description'},'untouched':'KEEP'},ensure_ascii=False,sort_keys=True)
    return json.dumps({mid:{'defaultMessage':message,'description':'keep-description'},'untouched':{'defaultMessage':'KEEP','description':'keep-untouched'}},ensure_ascii=False,sort_keys=True)

def correct_implementation(gates,cases,schemas):
    by={g['gate_id']:g for g in gates}
    def replace_cases(gid,vs):
        cases[:]=[c for c in cases if c['gate_id']!=gid]
        for i,v in enumerate(vs,1):
            c=dict.fromkeys(schemas['cases.csv'],'')
            c.update(case_id=f'{gid}-case-{i:03}',gate_id=gid,variation_setup=json.dumps(v,ensure_ascii=False,sort_keys=True),applicability_id=by[gid]['applicability_id'],fixture_state='specified-not-materialized',current_result='unassessed',adapter=v.get('adapter',''),os=v.get('os',''),edit_variation=v.get('edit',''),expected_target=v.get('expected_target',''))
            if v.get('format') in ['ARB','FormatJS']:c['applicability_id']='format-'+v['format']
            cases.append(c)
    q=by['WL-Q01'];q.update(fixture_setup='Use complete icu_messages and icu_qa records in protocol-gold.json. Every case embeds the exact source/target document, locale, expected runtime vectors and issue anchors. missing-other removes only gender/male/count/other. Span coordinates are Unicode scalar offsets in target raw message, before outer JSON escaping; adapter spans normalize to this coordinate system.',action='Load the exact case source/target documents in the named format; enable ICU check and run through selected adapter. Invalid case must identify expected rule, argument, named branch and overlapping anchor (EOF for missing final brace). Reset to its complete repaired target and rerun. Valid case must emit zero ICU issues and execute every exact locale/argument/runtime vector. Accept valid Japanese selector differences. Saving drafts remains possible; configured approval/delivery blocks invalid input.',observable_oracle='All literal raw-message code points and format wrapper metadata survive; invalid issues identify every specified rule/argument/branch and anchor without panic, valid controls have zero issues and exact expected runtime output. Missing-other identifies gender/male/count, not an unnamed innermost branch; repaired target clears its diagnostic. Every vectors/issue predicate in protocol-gold.json is required.')
    q['match_criterion']=q['observable_oracle']
    vs=[]
    variants=['valid-nested','missing-other','argument-type-change','unbalanced-brace','valid-ja-selector-difference','valid-offset-ordinal','placeholder-missing','placeholder-extra','valid-literals']
    for fmt in ['ICU-generic','ARB','FormatJS']:
        for variant in variants:
            record=copy.deepcopy(ICU_QA[variant])
            if 'message_ids' in record:
                record['messages']={mid:dict(copy.deepcopy(ICU_MESSAGES[mid]),source_document=wrapped(fmt,mid,ICU_MESSAGES[mid]['source'],ICU_MESSAGES[mid]['source_locale']),target_document=wrapped(fmt,mid,ICU_MESSAGES[mid]['target'],ICU_MESSAGES[mid]['target_locale'])) for mid in record['message_ids']}
            else:
                record.update(source_document=wrapped(fmt,'nested',record['source'],record['source_locale']),target_document=wrapped(fmt,'nested',record['target'],record['target_locale']),repaired_target=TARGET_NESTED)
            for adapter in ['UI','API','CLI','MCP']:vs.append(dict(format=fmt,variant=variant,adapter=adapter,oracle=record))
    replace_cases('WL-Q01',vs)
    q=by['WL-Q03'];q.update(fixture_setup='Use exact message/leaf/removal/runtime manifests in protocol-gold.json. Start from the literal initial_target raw message and its initial_target_document wrapper embedded in each case. Required source and final target documents are also embedded in each case. Target locale ja for nested messages; en for independent offset/ordinal/apostrophe grammar controls. Native producer/runtime/ICU and CLDR builds remain acquisition obligations.',action='Through case adapter edit each leaf named in the exact manifest and save with stable branch identity. For nested-pruned first edit all six one/other leaves to nested-retain values, then explicitly remove exactly three named one selectors via the editor. Save, close/reopen, export same format; independent parser compares complete raw message, exact leaf values and removed-path set; renderer executes every case argument vector in declared target locale. Inspect retained Japanese one leaves in AST: they are not reachable under ja cardinal rules.',observable_oracle='Exported raw target equals the complete case target string and named leaf map; removed paths are absent only for nested-pruned. Unrelated messages, ARB locale/description and FormatJS description/IDs remain unchanged. Every declared runtime vector equals its full expected string, including offset/exact-number precedence, ordinal suffixes, literal apostrophe, quoted braces, quoted # and doubled apostrophes. All edits and deletions survive restart; valid Japanese selector pruning passes completeness.')
    q['match_criterion']=q['observable_oracle']
    vs=[]
    for fmt in ['ICU-generic','ARB','FormatJS']:
        for adapter in ['desktop','CLI','MCP']:
            for mid,m in ICU_MESSAGES.items():vs.append(dict(format=fmt,adapter=adapter,message=mid,oracle=copy.deepcopy(m),source_document=wrapped(fmt,mid,m['source'],m['source_locale']),initial_target_document=wrapped(fmt,mid,m['initial_target'],m['target_locale']),expected_target_document=wrapped(fmt,mid,m['target'],m['target_locale']),expected_target=m['target']))
    replace_cases('WL-Q03',vs)
    # Q02 now identifies the exact malformed target/repair and format wrapper.
    by['WL-Q02']['fixture_setup']='Use unbalanced-brace from protocol-gold.json icu_qa: target='+unbalanced+'; repaired target='+TARGET_NESTED+'. The missing character is the final gender closing brace, with expected EOF anchor. ARB/FormatJS source/target wrappers follow Q01 and retain all metadata; generic ICU has explicit flag off→on→off.'
    u=by['WL-U01'];u.update(fixture_setup=u['fixture_setup']+' Native-input vectors in protocol-gold.json give exact initial strings, logical Unicode-scalar and UTF8 selections, actions, final carets/text and undo restoration. Reset each vector independently; do not substitute visual screen coordinates for logical RTL positions. Preserve decomposed e+U+0301 and woman+ZWJ+laptop code points.',action='Complete original keyboard plural/conflict workflow, then execute every embedded input_vector independently in the case OS/picker/scale/theme/assistive tuple. Set exact logical selection, perform its literal input or one Backspace, inspect expected text and caret, then undo once and compare exact initial text. Use actual OS IME for ime; native keyboard and screen reader must expose the same logical RTL selection. Record composition/focus/selection traces and video.',observable_oracle='Each input_vector produces its exact expected text, logical scalar/UTF8 caret and exact undo restoration, with no adjacent character loss or normalization. IME Enter commits 日本語 once without confirmation/navigation. Every plural field and conflict triplet remains named/readable/reachable, draft preserved, with no clipping/focus trap at 200%. Every input vector is mandatory in every native tuple.')
    u['match_criterion']=u['observable_oracle']
    for c in cases:
        if c['gate_id']=='WL-U01':
            v=json.loads(c['variation_setup']);v['input_vectors']=copy.deepcopy(INPUT_VECTORS);c['variation_setup']=json.dumps(v,ensure_ascii=False,sort_keys=True)
    r=by['WL-F08'];r['fixture_setup']+=' Add native typed data <data name="answer" type="System.Int32, mscorlib"><value>42</value><comment>KEEP-TYPED</comment></data>. Pin .NET Framework producer/assembly build resolving this exact type; its runtime output must be boxed System.Int32 value42, not string "42". Keep fixture typed-data manifest in protocol-gold.json.'
    r['observable_oracle']+=' Native ResXResourceReader/resgen+ResourceManager returns answer as System.Int32 value42 with exact type attribute, comment and value text unchanged; an absent typed record or stringified42 fails.';r['match_criterion']=r['observable_oracle']
    r=by['WL-F10'];r.update(fixture_setup='Complete initial and expected-edit file strings, encoding and exact Java loader are in protocol-gold.json properties. Both UTF8-reader and ISO8859-1 Unicode-escaped dialects contain keep=日本語 (raw or escapes), escaped path C:\\tmp and a physical continued=first\\ newline two-space second line, whose loaded value is firstsecond. Preserve LF lines, comment and exact unrelated bytes. Pin native JDK producer/loader before materialization.',action='For case dialect load exact initial bytes with its declared native Java loader. Import through adapter; no-op leaves all file bytes unchanged; single-edit changes only hello to case expected target (raw UTF8 or exact Unicode escapes). Save/restart/export; independently compare file text, encoding and loaded Java values including continuation and escaped path.',observable_oracle='No-op raw bytes equal exact initial file; single-edit raw decoded file equals exact expected-edit string with only hello replaced. Native Java loader returns hello=こんにちは {0}, keep=日本語, path=C:\\tmp and continued=firstsecond for single-edit; no-op hello remains Hello {0}. Continuation line breaks/indent and comments are unchanged; dialect encoding and escape form cannot be silently switched.')
    r['match_criterion']=r['observable_oracle']
    vs=[]
    for edit in ['no-op','single-edit']:
        for adapter in ['desktop','CLI','MCP']:
            for dialect,p in PROPERTIES.items():vs.append(dict(edit=edit,adapter=adapter,dialect=dialect,oracle=copy.deepcopy(p),expected_target=p['initial'] if edit=='no-op' else p['expected_edit']))
    replace_cases('WL-F10',vs)

def correct_metrics(gates,cases):
    by={g['gate_id']:g for g in gates}
    g=by['WL-M-interoperability']
    g['action']='Select the explicit case handoff_kind. Native-file: clock first import command through intended edit/no-op, export and successful original consumer compile/load. Git-review-allowed: start with the G05 reviewed translation branch already pushed; clock explicit Create MR/PR action through server acknowledgement, remote query of exactly one review request and verified source/target/diff/actor; include dropped-response retry. Git-review-denied: clock explicit Create MR/PR action using the denied token through actionable authorization rejection and independently queried zero-effect audit; no new review request, commit, branch mutation or translated-data leak. These Git outcomes require no native file consumer output. Record active time, interventions, response/request IDs and before/after remote manifests separately by backend, permission and adapter. '+g['action'][g['action'].index('Protocol must be reviewed'):]
    g['match_criterion']='For native-file cases every acquired original consumer accepts exact intended artifact without repair and file-correctness is matched. For Git-review-allowed cases exactly one attributable request has intended source/target/diff and replay creates none extra. For Git-review-denied cases explicit auth failure and zero remote request/commit/branch/data effects are independently evidenced. Complete case-specific timing data is required but no speed win is part of match.'
    g['exceed_criterion']='Each native-file or Git backend/permission/adapter handoff stratum has median paired completion-time ratio<=0.80 and upper95% ratioCI<1, with no extra interventions or correctness regression. Denial measures time to safe actionable rejection plus zero-effect verification; it cannot claim a delivered artifact or accepted review request.'
    g['observable_oracle']='MATCH: '+g['match_criterion']+' EXCEED: '+g['exceed_criterion']
    for c in cases:
        if c['gate_id']=='WL-M-interoperability':
            v=json.loads(c['variation_setup']);v['handoff_kind']='Git-review-'+v['permission'] if c['source_gate_id'] in ['WL-G06','WL-G07'] else 'native-file'
            v['clock']='create-review-action→ack+remote-manifest' if v['handoff_kind']=='Git-review-allowed' else 'create-review-action→auth-error+zero-effect-audit' if v['handoff_kind']=='Git-review-denied' else 'first-import→native-consumer-acceptance'
            c['variation_setup']=json.dumps(v,ensure_ascii=False,sort_keys=True)
    g=by['WL-M-linguistic'];g.update(match_criterion=LINGUISTIC_MATCH,exceed_criterion=LINGUISTIC_EXCEED)
    g['action']=LINGUISTIC_CONTROLS+' '+g['action'][g['action'].index('Protocol must be reviewed'):]
    g['observable_oracle']='MATCH: '+g['match_criterion']+' EXCEED: '+g['exceed_criterion']
