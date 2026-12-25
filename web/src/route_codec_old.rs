use super::*;
use crate::control_emission::when;

pub(crate) fn emit_guards(plan: &Plan, reached: &[u32]) -> Result<String, String> {
    if plan.route_guards.is_empty() {
        return Ok(String::new());
    }
    // The tab that the author put a page into; a page beside the tabs opens in any of them.
    let tab_of = |index| {
        std::iter::once(index)
            .chain(crate::routes::declared_ancestors(plan, index))
            .find(|&i| plan.routes[i].tab)
            .map(|i| plan.str(plan.routes[i].name))
    };
    let mut by_route = std::collections::BTreeMap::<&str, Vec<String>>::new();
    let has_settled = crate::resource::sources::guards_wait(plan);
    for g in &plan.route_guards {
        let Some(route) = plan.routes.get(g.route.0 as usize) else {
            continue;
        };
        let Some(target) = plan.routes.get(g.redirect_to.0 as usize) else {
            continue;
        };
        let target_idx = g.redirect_to.0 as usize;
        let pred_js = crate::expr::expr(plan, g.predicate)?;
        let res_ids = plan.route_guard_resources(g);
        let res_js = comma(res_ids.iter());
        by_route
            .entry(plan.str(route.name))
            .or_default()
            .push(format!(
                "[()=>({pred_js})===true,{},{},[{res_js}]{}]",
                quote(plan.str(target.pattern)),
                if takes_next(plan, g) { "1" } else { "0" },
                tab_of(target_idx).map_or(String::new(), |name| format!(",{}", quote(name))),
            ));
    }
    let mut js = String::new();
    if has_settled {
        let hold_set = plan
            .route_hold_slot()
            .and_then(|id| reached.binary_search(&id.0).ok())
            .map(|idx| format!("s{idx}=v;"))
            .unwrap_or_default();
        let part = keeps_part(plan);
        let (part, decided) = (
            pick(part, ",routePart=[]"),
            pick(part, "if(!v)routePart=[];"),
        );
        js.push_str(&format!(
            "var routeSettled=new Set(),routeAsk;let routeHolding=false{part};function routeSetHold(v){{routeHolding=!!v;{decided}{hold_set}}}"
        ));
    }
    js.push_str("const routeGuards=new Map([");
    for (i, (rname, rules)) in by_route.iter().enumerate() {
        if i > 0 {
            js.push(',');
        }
        js.push_str(&format!("[{},[{}]]", quote(rname), rules.join(",")));
    }
    js.push_str("]);");
    let reset = crate::routes::operations(plan).reset;
    let (hold_check, set_hold_true, set_hold_false) = if has_settled {
        // A reading of the browser has arrived once its row carries a sequence number.
        let read = pick(
            crate::resource::sources::guards_read(plan),
            "||resources[r].platform?.sequence",
        );
        let fenced = pick(reset, "!routeFenceNext&&");
        (
            format!(
                "if(!g[3].every(r=>{fenced}routeSettled.has(r){read}))return {{...cur,held:true}};"
            ),
            "routeSetHold(true);",
            "routeSetHold(false);",
        )
    } else {
        (String::new(), "", "")
    };
    // A refused first page of another tab resets the router, unless the page that its guard names is
    // open and every other tab stands on its first page. One such page is enough: guards that name
    // two pages would otherwise take turns. The refusal signals the other windows. After a signal
    // sent or heard (`routeRefused`) they know, so a page that is still refused sends no other.
    let (mut refusals, mut note_refusal, mut reset_tabs) = ("", "", String::new());
    if crate::routes::refusable_tabs(plan) {
        refusals = "let refused=false;";
        let (signal, before, after) = if reset {
            js.push_str("let routeRefused=false;");
            note_refusal = "routeRefused=refused;";
            (
                "routeRefused||routeFenceNext||routeFenceBump();",
                "const told=routeRefused||routeFenceNext,sent=routeFenceNext;",
                "if(told)routeFenceNext=sent;",
            )
        } else {
            Default::default()
        };
        reset_tabs = format!(
            "if(refused||=nav.stack.at(-1)[1]===adm.row.name&&tabs.every(t=>t[0]===nav.tab||t[1].length<2)){{{signal}break;}}\
{before}{set_hold_false}nav=routeMove('reset',nav,adm.url+(adm.fragment?'#'+adm.fragment:''),adm);{after}return;"
        );
    }
    // `next` names the page that the visitor asked for, also where a page below it or another tab
    // is the refused one. The page that a guard names can have a guard that reads the router, so
    // `routeGuardEnforce` asks again once that page is open.
    let part = pick(
        keeps_part(plan),
        "routePart[0]===top&&routePart[1]?'#'+routePart[1]:",
    );
    let (from, top, forward) = if plan.route_guards.iter().any(|g| takes_next(plan, g)) {
        (
            "(d,top=[0,d.row.name,d.url,0,0,d.fragment])",
            ",asked",
            format!("if(routeURL(t,true).row.name!==top[1]&&g[2]&&!t.includes('next='))t+=(t.includes('?')?'&':'?')+'next='+urlEncode(top[2]+(top[5]?'#'+top[5]:{part}''));"),
        )
    } else {
        ("d", "", String::new())
    };
    let tabs = plan.routes.iter().any(|row| row.tab);
    let tab = pick(tabs, "cur.tab=g[4];");
    // The compact router has one tab and does not name it.
    let same_tab = pick(crate::routes::expanded(plan), "&&(!adm.tab||adm.tab===nav.tab)");
    // What opens over a refused first page is no sheet, since that page no longer shows. A modal page
    // that is open already stays what it is.
    let sheets = crate::routes::split::declared_sheets(plan);
    let page = pick(
        sheets,
        "if(!(routeTop()[0]<published?.next))sheetShown.delete(e[0]);",
    );
    // A message of another window can arrive before the slots and the guard table exist. Hoist
    // only the binding, so its `typeof` check waits for this assignment.
    js.push_str(&format!(
        "var routeAdmit={from}=>{{\
let cur=d,hop=0,red=false;\
while(hop++<routeRows.length){{\
const gs=routeGuards.get(cur.row.name);if(!gs)break;\
let moved=false;\
for(const g of gs){{\
{hold_check}\
let ok=false;try{{ok=g[0]()===true;}}catch{{ok=false;}}\
if(!ok){{\
let t=g[1];\
{forward}\
cur=routeURL(t,true);{tab}red=true;moved=true;break;\
}}\
}}\
if(!moved)break;\
}}\
if(red){{cur.redirected=true;cur.status=302;}}\
return cur;}};"
    ));
    js.push_str(&format!(
        "function routeGuardEnforce(hop=0,asked){{\
const stack=nav.stack,top=stack.at(-1);if(!top)return;asked??=top;\
for(const e of stack){{\
const d=routeURL(e[2]+(e[5]?'#'+e[5]:''),true),adm=routeAdmit(d{top});\
if(adm.held){{{set_hold_true}return;}}\
if(adm.redirected&&(stack.length!==2||adm.row.name!==top[1])){{{set_hold_false}const back=e===top&&stack.length>1{same_tab};nav=routeMove(back?'go':'open',back?routeMove('back',nav,''):nav,adm.url+(adm.fragment?'#'+adm.fragment:''),adm);{page}if(hop<routeRows.length)return routeGuardEnforce(hop+1,asked);break;}}\
}}\
if(nav.tabs){{\
let tabs=nav.tabs,cloned=false;{refusals}\
for(let ti=0;ti<tabs.length;ti++){{\
const t=tabs[ti];\
if(t[0]===nav.tab)continue;\
for(let i=0;i<t[1].length;i++){{\
const e=t[1][i],d=routeURL(e[2]+(e[5]?'#'+e[5]:''),true),adm=routeAdmit(d{top});\
if(adm.held){{{set_hold_true}return;}}\
if(adm.redirected){{if(i>0){{if(!cloned){{tabs=tabs.map(x=>[...x]);cloned=true;}}tabs[ti][1]=t[1].slice(0,i);}}else{{{reset_tabs}}}break;}}\
}}\
}}\
if(cloned)nav=routeShape({{tabs,tab:nav.tab,next:nav.next}});{note_refusal}\
}}\
{set_hold_false}}}"
    ));
    Ok(js)
}


pub(super) fn emit(spec: &CodecSpec, opening: bool) -> String {
    let param_names = spec.param_names();
    let query_names = spec.all_query_names();
    let has_path_params = !param_names.is_empty();
    let has_queries = !query_names.is_empty();
    let has_fallback = spec.routes.iter().any(|r| r.notfound);
    let has_scoped_queries = spec.has_route_scoped_queries();
    let has_typed = spec.has_typed_params();
    let has_redirects = !spec.redirects.is_empty();
    let has_identity_queries = !spec.identity_queries.is_empty();

    let tab_contexts: Vec<&str> = spec
        .routes
        .iter()
        .filter(|r| r.tab && !r.notfound && r.path_params().next().is_none())
        .filter(|r| r.required_queries.is_empty())
        .map(|r| r.name.as_str())
        .collect();
    let destinations = spec.routes.iter().filter(|r| !r.notfound && !r.tab).count();
    let has_tab_contexts = tab_contexts.len() >= 2 && destinations > 0;
    let share_contexts = has_tab_contexts && destinations > 1;
    let shared = spec.reserve_literals && has_path_params;
    let rows: Vec<Json> = spec
        .routes
        .iter()
        .map(|r| {
            let parts = split_parts(&r.pattern, r.notfound);
            let canonical = exact_location::url::canonical(&r.pattern);
            let spell = split_parts(&canonical, r.notfound);
            let mut row = json!({
                "name": r.name,
                "parts": parts,
            });
            if !opening {
                row["parent"] = json!(r.stack_parent);
            }
            if r.notfound {
                row["notfound"] = json!(r.notfound);
            }
            if has_tab_contexts && !r.notfound && !r.tab {
                if !share_contexts {
                    row["contexts"] = json!(tab_contexts);
                }
                let default = crate::routes::locations::ancestor_tab(
                    &tab_contexts,
                    r.parent,
                    spec.routes.len(),
                    |idx| {
                        let row = spec.routes.get(idx as usize)?;
                        Some((&row.name, row.parent))
                    },
                );
                if share_contexts || default.is_some() {
                    row["defaultContext"] = json!(default);
                }
            }
            use exact_plan::RoutePresentation::*;
            match r.presentation {
                Push => {}
                Sheet => row["presentation"] = json!("sheet"),
                FullScreen => row["presentation"] = json!("fullscreen"),
                ModalOnCompact => row["presentation"] = json!("modalOnCompact"),
            }
            if r.pattern.contains('%') {
                row["literals"] = json!(pattern_literals(&r.pattern[1..]));
            }
            if spell != parts {
                row["spell"] = json!(spell);
            }
            if has_scoped_queries {
                let mut names: Vec<_> = r.query_names.iter().chain(&spec.shared_queries).collect();
                names.sort_unstable();
                names.dedup();
                row["queries"] = json!(names);
                if !r.required_queries.is_empty() {
                    row["req"] = json!(r.required_queries);
                }
            }
            if !r.types.is_empty() {
                row["types"] = json!(r.types);
            }
            if spec.has_splits {
                let mut anc = Vec::new();
                let mut cur = r.parent;
                for _ in 0..spec.routes.len() {
                    let Some(pi) = cur else {
                        break;
                    };
                    anc.push(pi);
                    cur = spec.routes.get(pi as usize).and_then(|pr| pr.parent);
                }
                if !anc.is_empty() {
                    row["anc"] = json!(anc);
                }
            }
            if !r.identity_defaults.is_empty() {
                row["idQ"] = json!(r.identity_defaults);
            }
            if let Some(pages) = &r.static_pages {
                row["pages"] = json!(pages);
            }
            row
        })
        .collect();
    let has_spelling = rows.iter().any(|row| row.get("spell").is_some());
    let has_static_pages = spec.routes.iter().any(|r| r.static_pages.is_some());

    let mut data = json!({"routeRows": rows});
    let mut keys = vec!["routeRows"];
    if !opening || has_path_params {
        keys.push("paramNames");
        data["paramNames"] = json!(param_names);
    }
    if has_queries {
        keys.push("queryNames");
        data["queryNames"] = json!(query_names);
    }
    if has_redirects {
        let redirect_rows: Vec<Json> = spec
            .redirects
            .iter()
            .map(|rd| {
                let parts = split_parts(&rd.from_pattern, false);
                json!([parts, rd.to_route, rd.param_map, rd.status])
            })
            .collect();
        keys.push("routeRedirects");
        data["routeRedirects"] = Json::Array(redirect_rows);
    }

    if has_identity_queries {
        keys.push("identityQueries");
        data["identityQueries"] = json!(spec.identity_queries);
    }

    let mut js = format!("const {{{}}}=", keys.join(","));
    js.push_str(&crate::sanitize::escape_inline_script(&data.to_string()));
    js.push(';');
    js.extend(include_str!("route-url-input.js").lines().map(str::trim));
    if has_path_params
        || has_queries
        || has_fallback
        || has_redirects
        || has_identity_queries
        || spec.has_open_window
        || tab_contexts.len() >= 2
    {
        js.push_str(crate::routes::ROUTE_ENCODER.trim_end());
    }

    let parts_expr = choose(has_spelling, "(row.spell||row.parts)", "row.parts");
    if has_path_params {
        let path = format!(
            "'/'+{parts_expr}.map(p=>params&&p.startsWith(':')?urlEncode(params[p.slice(1)]):p).join('/')"
        );
        if shared {
            js.push_str(&format!("const formatPath=(row,params)=>{path};"));
            js.push_str(concat!(
                "function routePathname(row,params){const path=formatPath(row,params),owner=routeURL(path).row;",
                "if(owner!==row)urlRefuse('UnknownRoute',row.name,path+' belongs to '+owner.name+'. Choose a different path value.');",
                "return path;}",
            ));
        } else {
            js.push_str(&format!("const routePathname=(row,params)=>{path};"));
        }
        js.push_str("function routeParams(row,parts,values){const params=Object.fromEntries(paramNames.map(n=>[n,'']));row.parts.forEach((p,i)=>{if(p.startsWith(':')){const k=p.slice(1);if(values.has(k))urlRefuse('Duplicate',k,'put a path parameter only in the path');values.set(k,params[k]=parts[i]);}});return params;}");
    } else {
        js.push_str(&format!(
            "const routePathname=row=>'/'+{parts_expr}.join('/');"
        ));
    }

    if has_typed {
        js.push_str(concat!(
            "function routeCheckType(row,name,v){",
            "const t=row.types?.[name];if(!t)return;",
            "if(t==='u'){if(!/^(0|[1-9]\\d*)$/.test(v)||Number(v)>9007199254740991)urlRefuse('Type',name,'use an exact binary64 unsigned integer (0..=9007199254740991)');}",
            "else if(t==='i'){if(!/^(0|-?[1-9]\\d*)$/.test(v)||Math.abs(Number(v))>9007199254740991)urlRefuse('Type',name,'use an exact binary64 signed integer (-9007199254740991..=9007199254740991)');}",
            "else if(t==='b'){if(v!=='true'&&v!=='false')urlRefuse('Type',name,'use true or false');}",
            "else if(Array.isArray(t)&&!t.includes(v))urlRefuse('Type',name,'use a declared enum variant');",
            "}",
        ));
    }

    let (key_check, name_check) = if spec.numbered_queries.is_empty() {
        ("", "")
    } else {
        js.push_str("const numberedQueries=");
        js.push_str(&crate::sanitize::escape_inline_script(
            &json!(spec.numbered_queries).to_string(),
        ));
        js.push_str(";function numberedQuery(key){const m=/^(.+)-[1-9][0-9]*$/.exec(key);return !!m&&numberedQueries.includes(m[1]);}");
        ("&&!numberedQuery(key)", "&&!numberedQuery(name)")
    };
    js.push_str("function routeURL(raw,external=false){");
    // Keep separators inside the tail, including newlines in a malformed input.
    js.push_str(r"const [base,h]=raw.split(/#(.*)/s),[path,q]=base.split(/\?(.*)/s);");
    js.push_if(
        !opening,
        "const fragment=h?new URL('http://x/#'+h).hash.slice(1):'';",
    );
    js.push_str("const values=new Map();for(const pair of q?q.split('&'):[]){");
    js.push_str("const [k,v]=pair.split(/=(.*)/s);let key;");
    js.push_str("try{key=urlDecode(k)}catch(e){if(external)continue;if(v!=null)throw e}");
    if has_queries {
        js.push_str(
            &format!("if(external&&(!key||!key.startsWith('_')&&!queryNames.includes(key){key_check}))continue;"),
        );
    } else {
        js.push_str("if(external&&(!key||!key.startsWith('_')))continue;");
    }
    js.push_str("if(v==null)urlRefuse('Syntax',pair,'write each query parameter as name=value');");
    js.push_str("const value=urlDecode(v);");
    js.push_str("if(values.has(key))urlRefuse('Duplicate',key,'supply each parameter exactly once');values.set(key,value);}");

    js.push_str("const context=values.get('_context'),outlets=[...values].filter(([k])=>k.startsWith('_outlet.'));");
    js.push_str("for(const [k]of outlets)if(!/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(k.slice(8)))urlRefuse('Syntax',k,'use a declared outlet name');");
    js.push_str(r"if(!/^\/(?!\/)[^?#\\]*$/.test(path))urlRefuse('Syntax','path','use an origin-relative path without a fragment or backslash');");
    js.push_str("let segments=path==='/'?[]:path.slice(1).split('/').map(urlDecode);");

    if has_redirects {
        js.push_str(concat!(
            "let redirected=false,status;",
            "for(const [rParts,toRoute,pMap,rStatus]of routeRedirects){",
            "if(rParts.length!==segments.length)continue;",
            "const bound=Object.create(null);let ok=true;",
            "for(let i=0;i<rParts.length;i++){const rp=rParts[i],sv=segments[i];",
            "if(rp.startsWith(':')){if(!sv||sv==='.'||sv==='..'||/[\\/\\\\\\0]/.test(sv)){ok=false;break;}bound[rp.slice(1)]=sv;}",
            "else if(rp!==sv){ok=false;break;}}",
            "if(ok){const target=routeRows.find(r=>!r.notfound&&r.name===toRoute);",
            "segments=target.parts.map(tp=>tp.startsWith(':')?bound[pMap.find(([d])=>d===tp.slice(1))[1]]:tp);",
            "redirected=true;status=rStatus;break;}}",
        ));
    }

    let path = when(has_path_params);
    let notfound_filter = if has_fallback { "!r.notfound&&" } else { "" };
    let param_match = if has_static_pages {
        "!!segments[i]&&(!r.pages||r.pages.includes(segments[i]))"
    } else {
        "!!segments[i]"
    };
    // Test the capture marker before decoding. An escaped colon is literal.
    let literal = if spec.routes.iter().any(|r| r.pattern.contains('%')) {
        "(r.literals||r.parts)[i]===segments[i]"
    } else {
        "p===segments[i]"
    };
    let find = |condition: &str| {
        format!("routeRows.find(r=>{notfound_filter}r.parts.length===segments.length&&r.parts.every((p,i)=>{condition}))")
    };
    js.push_str("let row=");
    if has_typed && has_path_params {
        js.push_str(&find(&format!("!p.startsWith(':')&&{literal}")));
        js.push_str("||");
    }
    if has_path_params {
        js.push_str(&find(&format!("p.startsWith(':')?{param_match}:{literal}")));
    } else {
        js.push_str(&find(literal));
    }
    js.push(';');
    if has_fallback {
        js.push_str("const unmatched=!row;if(unmatched)row=routeRows.find(r=>r.notfound);else");
    } else {
        js.push_str("if(!row)urlRefuse('UnknownRoute',path,'open a URL the app declares');");
    }
    js.push_str("{values.delete('_context');for(const [k]of outlets)values.delete(k);}");

    if has_path_params {
        js.push_str("const params=routeParams(row,segments,values);");
    } else {
        js.push_str("const params={};");
    }

    // Without queries only path parameters can remain, and only names need sorting.
    if !has_queries && !has_scoped_queries && spec.numbered_queries.is_empty() && !has_typed {
        let sort = pick(!spec.preserve_query_order, ".sort()");
        let check = path("if(!row.parts.includes(':'+k))");
        js.push_str(&format!("const keys=[...values.keys()]{sort};for(const k of keys){check}urlRefuse('UnknownParameter',k,'use a parameter declared on this destination');"));
        if has_path_params {
            js.push_str(r"for(const k of keys)if(/^[.]{0,2}$|[\/\\\0]/.test(values.get(k)))urlRefuse('Type',k,'exclude ., .., separators and NUL from path segments');");
        }
    } else {
        js.push_str(if spec.preserve_query_order {
            "const ordered=[...values];"
        } else {
            "const ordered=[...values].sort(([a],[b])=>a<b?-1:a>b?1:0);"
        });
        if has_scoped_queries {
            let is_path = choose(has_path_params, "row.parts.includes(':'+name)", "false");
            js.push_str(&format!(
            "const allowed=row.queries||queryNames,kept=[];for(const [name,value]of ordered){{if({is_path}){{kept.push([name,value]);continue;}}if(!allowed.includes(name){name_check}){{if(external)continue;urlRefuse('UnknownParameter',name,'use a parameter declared on this destination');}}kept.push([name,value]);}}"
        ));
        } else {
            let query_ok = choose(has_queries, "!queryNames.includes(name)", "true");
            let path_ok = path("&&!row.parts.includes(':'+name)");
            js.push_str(&format!(
            "for(const [name]of ordered)if({query_ok}{path_ok}{name_check})urlRefuse('UnknownParameter',name,'use a parameter declared on this destination');"
        ));
        }

        js.push_if(has_path_params, "for(const [name,value]of ordered)if(row.parts.includes(':'+name)&&(!value||value==='.'||value==='..'||/[\\/\\\\\\0]/.test(value)))urlRefuse('Type',name,'exclude ., .., separators and NUL from path segments');");
    }
    let query_list = choose(has_scoped_queries, "kept", "ordered");
    if has_typed {
        js.push_str(&format!(
            "for(const [name,value]of {query_list})routeCheckType(row,name,value);"
        ));
    }
    js.push_if(has_scoped_queries, "if(row.req)for(const req of row.req)if(!kept.some(([n])=>n===req))urlRefuse('Missing',req,'supply the required query parameter');");

    if has_tab_contexts {
        js.push_str(
            "let ctxUrl,ctxParsed;if(context!==undefined){const child=routeURL(context);if(",
        );
        if share_contexts {
            js.push_str("row.defaultContext===undefined||!");
            js.push_str(&crate::sanitize::escape_inline_script(
                &json!(tab_contexts).to_string(),
            ));
        } else {
            js.push_str("!row.contexts||!row.contexts");
        }
        js.push_str(".includes(child.row.name))urlRefuse('Placement',child.row.name,'choose a context allowed by the destination');if(!(child.row.name===row.defaultContext&&!child.url.includes('?'))){ctxUrl=child.url;ctxParsed=child;}}");
    } else {
        js.push_str("if(context!==undefined)urlRefuse('Placement',routeURL(context).row.name,'choose a context allowed by the destination');");
    }
    js.push_str("for(const [name,value]of outlets){routeURL(value);urlRefuse('Placement',name.slice(8),'declare this outlet on its owning destination');}");

    // Opening already selected the owner. Only named construction needs the check.
    let formatter = choose(shared, "formatPath", "routePathname");
    let fallback = pick(
        has_fallback,
        "unmatched?new URL('http://x/'+segments.map(urlEncode).join('/')).pathname:",
    );
    let path_expr = format!("{fallback}{formatter}(row,params)");
    let url_expr = if has_tab_contexts && !has_queries && spec.numbered_queries.is_empty() {
        format!("({path_expr})+(ctxUrl===undefined?'':'?_context='+urlEncode(ctxUrl))")
    } else if has_queries || has_tab_contexts {
        let filter = path(".filter(([n])=>!row.parts.includes(':'+n))");
        if has_tab_contexts {
            js.push_str(&format!(
                "const qPairs={query_list}{filter}.slice();if(ctxUrl!==undefined){{qPairs.push(['_context',ctxUrl]);qPairs.sort((a,b)=>a[0]<b[0]?-1:a[0]>b[0]?1:0);}}const suffix=qPairs.map(([n,v])=>urlEncode(n)+'='+urlEncode(v)).join('&');"
            ));
        } else {
            js.push_str(&format!(
                "const suffix={query_list}{filter}.map(([n,v])=>urlEncode(n)+'='+urlEncode(v)).join('&');"
            ));
        }
        format!("({path_expr})+(suffix?'?'+suffix:'')")
    } else {
        path_expr
    };
    let extra = match (opening, has_redirects) {
        (true, _) => "",
        (_, true) => ",fragment,redirected,status",
        _ => ",fragment",
    };
    let ctx_extra = pick(has_tab_contexts, ",ctx:ctxParsed");
    js.push_str(&format!(
        "return {{row,params,url:{url_expr}{extra}{ctx_extra}}};}}"
    ));
    js
}


#[test]
fn random_specs_print_the_same_codec() {
    let mut seed = 1u64;
    let mut roll = move |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    let patterns = ["/", "/a", "/a/:id", "/a/:id/:sub", "/caf%C3%A9", "/caf\u{e9}/:id", "/b", "/b/new", "/\"</script>", "/x/:q", "/\u{2028}"];
    let mut shapes = std::collections::BTreeSet::new();
    for n in 0..20000 {
        let count = 1 + roll(6) as usize;
        let mut routes = Vec::new();
        for i in 0..count {
            let notfound = i + 1 == count && roll(3) == 0;
            let mut types = serde_json::Map::new();
            if roll(4) == 0 { types.insert("id".into(), json!(["u", "i", "b"][roll(3) as usize])); }
            if roll(6) == 0 { types.insert("sort".into(), json!(["New", "Old"])); }
            use exact_plan::RoutePresentation::*;
            routes.push(RouteSpec {
                name: format!("r{i}"),
                pattern: if notfound { String::new() } else { patterns[roll(patterns.len() as u64) as usize].into() },
                parent: (i > 0 && roll(2) == 0).then(|| roll(i as u64) as u32),
                stack_parent: (i > 0 && roll(2) == 0).then(|| roll(i as u64) as u32),
                tab: !notfound && roll(3) == 0,
                notfound,
                presentation: [Push, Sheet, FullScreen, ModalOnCompact][roll(4) as usize],
                query_names: if roll(4) == 0 { vec!["sort".into(), "edit".into()] } else { vec![] },
                required_queries: if roll(8) == 0 { vec!["edit".into()] } else { vec![] },
                identity_defaults: if roll(8) == 0 { vec![["sort".into(), "New".into()]] } else { vec![] },
                types,
                static_pages: (roll(8) == 0).then(|| vec!["one".into(), "</script>".into()]),
            });
        }
        let shared = if roll(3) == 0 { vec!["q".into(), "tag\"".into()] } else { vec![] };
        let spec = CodecSpec {
            numbered_queries: if !shared.is_empty() && roll(3) == 0 { vec!["q".into()] } else { vec![] },
            shared_queries: shared,
            preserve_query_order: roll(3) == 0,
            reserve_literals: roll(3) == 0,
            identity_queries: if routes.iter().any(|r: &RouteSpec| !r.query_names.is_empty()) && roll(2) == 0 { vec!["sort".into()] } else { vec![] },
            redirects: if roll(4) == 0 { vec![StaticRedirect { from_pattern: "/old/:n".into(), to_route: "r0".into(), param_map: vec![("id".into(), "n".into())], status: 301 }] } else { vec![] },
            routes,
            has_splits: roll(3) == 0,
            has_open_window: roll(4) == 0,
        };
        for opening in [false, true] {
            let new = crate::routes::codec::emit_new(&spec, opening);
            assert_eq!(new, emit(&spec, opening), "spec {n}");
            assert!(!new.contains("{*/") && !new.contains("/*}"), "a marker stays: {new}");
            shapes.insert(new.split_once(";function urlRefuse").unwrap().1.to_owned());
        }
    }
    println!("{} distinct codecs", shapes.len());
}
