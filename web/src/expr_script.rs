use super::Checked;
use crate::control_emission::pick;
use crate::plan::Plan;

pub(crate) fn finite_helper(plan: &Plan) -> &'static str {
    pick(plan.facts.expr_finite.get(), include_str!("finite.js"))
}

pub(crate) const SCRIPT_START: &str = "<script>(()=>{";

pub(crate) fn script(
    plan: &Plan,
    mut script: String,
    has_equality: bool,
    encodes: bool,
    census: &crate::census::Census,
) -> Checked<String> {
    let mut definitions = crate::head::helper(plan, census);
    definitions.push_str(
        &plan
            .facts
            .expr_helpers
            .get()
            .definitions(plan.facts.development, has_equality)?,
    );
    if super::Helper::Custom.needed(plan) {
        let adopt = if census.sdui_document {
            use crate::sdui::publish::STYLE_BODY;
            let mut body = STYLE_BODY.to_owned();
            if census.development {
                use crate::events::Template;
                // The host table contains complete static CSS. Only the live suffix
                // goes through the bounded writer for dynamic declarations.
                body.patch("for(const d of sv.split(';'))", r#"
if(base){
  const style=document.createElement('div').style;
  style.cssText=base;
  for(const k of style)node.style.setProperty(k,style.getPropertyValue(k),style.getPropertyPriority(k));
}
for(const d of sv.slice(base?.length||0).split(';'))"#)?;
            }
            definitions.push_str(&format!("function $sduiStyle(node,value,base){{{body}}}"));
            // Retire the published class so removing a live property cannot reveal its initial value.
            definitions.push_str("function $unhoist(node){const c=node.classList[0];if(c?.startsWith('x3s-'))node.classList.remove(c);}");
            "$unhoist(node)"
        } else {
            "node._row?.attrs"
        };
        let writer = if census.development {
            "hostBindStyle(node,attrs['data-site'],base);"
        } else if census.sdui_document {
            "$sduiStyle(node,base);"
        } else {
            "node.setAttribute('style',base);"
        };
        definitions.push_str(&crate::control_emission::parts(
            include_str!("custom-write.js"),
            &[("adopt", adopt), ("style", writer)],
        )?);
    }
    definitions.push_str(crate::routes::encoder(plan, encodes));
    script.insert_str(SCRIPT_START.len(), &definitions);
    Ok(script)
}
