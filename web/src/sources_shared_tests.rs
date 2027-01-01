use super::super::{decode_reply, helpers, skipped::Marks};
use crate::plan::Plan;

const APP: &str = r#"
type Author = { id: string, name: string, bio: string?, avatar: string?, followers: number }
type Post = { id: string, author: Author, kind: enum<"text", "image">, tags: string[2], parts: Author[] skip invalid, likes: number }
type Page = { cursor: string?, feed: Post[] }
source home() -> Page:
  url "https://a.test/home"
source likes() -> Page:
  url "https://a.test/likes"
source post() -> Post:
  url "https://a.test/post"
component App:
  resource home = home() as shape Page
  resource likes = likes() as shape Page
  resource post = post() as shape Post
  view:
    text "{home.feed.length} {likes.feed.length} {post.likes}"
"#;

/// The values, the message of a refusal and the warnings are those of a reader written in place.
#[test]
fn a_shared_reader_reads_as_one_written_in_place() {
    let compiled = contract::compile(APP).unwrap();
    let plan = Plan::new(&compiled);
    let helpers = helpers(&plan);
    let mut decoders = String::new();
    for row in &plan.resources {
        let name = plan.str(row.source);
        let marks = Marks::of(&plan, name);
        let [shared, own] = [true, false].map(|shares| {
            decode_reply(&plan, row.ty, "v", Some(name), false, None, marks, shares).unwrap()
        });
        assert!(shared.contains("$read"), "{name}: {shared}");
        assert!(!own.contains("$read"), "{name}: {own}");
        assert!(4 * shared.len() < own.len(), "{name}: {shared}");
        decoders.push_str(&format!("{name}:[v=>{shared},v=>{own}],"));
    }
    let maximum =
        crate::list_maximum::runtime(&plan, false, crate::list_maximum::Carrier::Transaction);
    crate::tests::run_js(&format!(
        r#"{helpers}{maximum}
        const decoders={{{decoders}}},said=[];console.warn=line=>said.push(line);
        const ann={{id:'u',name:'Ann',bio:null,avatar:'a',followers:3}};
        const good={{id:'p',author:ann,kind:'text',tags:['a','b'],parts:[ann],likes:1}};
        const posts=[good,
          {{...good,parts:[ann,{{...ann,name:4}},ann]}},
          {{...good,tags:['a','b','c']}},
          {{...good,author:{{...ann,followers:'3'}}}},
          {{...good,kind:'video'}},
          {{...good,likes:undefined}},
          null];
        let refused=new Set(),warned=0;
        for(const [name,pair] of Object.entries(decoders))for(const post of posts){{
          const answer=JSON.stringify(name==='post'?post:{{cursor:null,feed:[good,post]}});
          const [shared,own]=await Promise.all(pair.map(async decode=>{{
            let read;try{{read=JSON.stringify(decode(JSON.parse(answer)))}}catch(e){{read='refused '+e.message;refused.add(e.message)}}
            return read;
          }}));
          if(shared!==own)throw Error(name+': '+shared+' not '+own);
          await null;
          const lines=said.splice(0);
          if(lines.length%2||lines.some((line,i)=>!lines.slice(0,i).concat(lines.slice(i+1)).includes(line)))throw Error(name+': '+lines);
          warned+=lines.length;
        }}
        if(!warned)throw Error('no item was left out');
        if(![...refused].some(m=>m.includes('likes.feed[].tags')))throw Error('paths: '+[...refused]);
        "#
    ));
}
