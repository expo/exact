//! Which declared pictures an app keeps between launches (LLP 1162.003 D3).
use exact_plan::{Plan, TypeKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PictureCache {
    pub account: String,
    pub sources: Vec<String>,
}

impl PictureCache {
    pub fn read(host: &serde_json::Value) -> Result<Option<Box<Self>>, String> {
        host.get("pictureCache")
            .map(|value| Box::<Self>::deserialize(value).map_err(|e| format!("pictureCache: {e}")))
            .transpose()
    }

    pub fn check(&self, plan: &Plan) -> Result<(), String> {
        if !plan.slots.iter().any(|slot| {
            slot.owner.is_none()
                && plan.str(slot.name) == self.account
                && plan.type_(slot.ty).kind == TypeKind::String
        }) {
            return Err(format!("Set pictureCache.account to a string state of the root component. Clear it on sign-out. No such state is named `{}`.", self.account));
        }
        if self.sources.is_empty() {
            return Err(
                "List the sources to keep in pictureCache.sources, or remove pictureCache.".into(),
            );
        }
        for source in &self.sources {
            let Some(fetch) = plan.fetch_named(source).filter(|f| plan.answers_picture(f)) else {
                return Err(format!("Remove `{source}` from pictureCache.sources. It needs a declared source that answers Image."));
            };
            let headers = plan.fetch_parts(fetch.headers);
            let mut bearer = false;
            for (key, value) in headers {
                if key.eq_ignore_ascii_case("accept") && !value.contains('{') {
                    continue;
                }
                let parameter = value
                    .strip_prefix("Bearer {")
                    .and_then(|v| v.strip_suffix('}'));
                bearer = !bearer
                    && key.eq_ignore_ascii_case("authorization")
                    && parameter.is_some_and(|name| {
                        !name.is_empty()
                            && !name.contains(['{', '}', ':'])
                            && !plan.str(fetch.url).contains(&format!("{{{name}}}"))
                    });
                if !bearer {
                    break;
                }
            }
            if !bearer {
                return Err(format!("In `{source}`, pass the token only in `header \"Authorization\" \"Bearer {{token}}\"`. pictureCache also allows a fixed Accept header."));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"source thumb(id: string, token: string) -> Image:
  url "https://example.com/{id}"
  header "Authorization" "Bearer {token}"

component App:
  state userId = "one"
  state number = 1
  resource cover = thumb("a", "demo")
  view:
    image cover.src alt="Cover"
"#;

    #[test]
    fn picture_cache_requires_an_account_and_a_header_only_credential() {
        let plan = contract::compile(GOOD).unwrap();
        let mut policy = PictureCache {
            account: "userId".into(),
            sources: vec!["thumb".into()],
        };
        policy.check(&plan).unwrap();
        for source in [
            GOOD.replace("com/{id}", "com/{id}?token={token}"),
            GOOD.replace("Authorization", "X-Token"),
            GOOD.replace("Bearer ", "Basic "),
        ] {
            let plan = contract::compile(&source).unwrap();
            assert!(policy.check(&plan).unwrap_err().contains("Authorization"));
        }
        for name in ["missing", "number"] {
            policy.account = name.into();
            assert!(policy.check(&plan).unwrap_err().contains("account"));
        }
        policy.account = "userId".into();
        policy.sources = vec!["missing".into()];
        assert!(policy.check(&plan).unwrap_err().contains("missing"));
        policy.sources.clear();
        assert!(policy.check(&plan).unwrap_err().contains("sources"));
    }
}
