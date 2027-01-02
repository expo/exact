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
    let mut shared_bytes = helpers.len() - helpers.find("const $read").unwrap();
    let mut inline_bytes = 0;
    let mut decoders = String::new();
    for row in &plan.resources {
        let name = plan.str(row.source);
        let marks = Marks::of(&plan, name);
        let [shared, own] = [true, false].map(|shares| {
            decode_reply(&plan, row.ty, "v", Some(name), false, None, marks, shares).unwrap()
        });
        assert!(shared.contains("$read"), "{name}: {shared}");
        assert!(!own.contains("$read"), "{name}: {own}");
        shared_bytes += shared.len();
        inline_bytes += own.len();
        decoders.push_str(&format!("{name}:[v=>{shared},v=>{own}],"));
    }
    assert!(
        shared_bytes < inline_bytes,
        "{shared_bytes} >= {inline_bytes}"
    );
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
          const results=[];
          for(const decode of pair){{
            let read;try{{read=JSON.stringify(decode(JSON.parse(answer)))}}catch(e){{read='refused '+e.message;refused.add(e.message)}}
            await null;
            results.push([read,said.splice(0)]);
          }}
          const [shared,own]=results;
          if(JSON.stringify(shared)!==JSON.stringify(own))throw Error(name+': '+shared+' not '+own);
          const lines=shared[1];
          if(post===posts[1]){{
            const total=name==='post'?3:4;
            if(lines.length!==1||!lines[0].startsWith('Post.parts left out 1 of '+total+' items. The first was item 1: '))throw Error(name+': '+lines);
            warned++;
          }}else if(lines.length)throw Error(name+': '+lines);
        }}
        if(warned!==3)throw Error('no item was left out');
        if(![...refused].some(m=>m.includes('likes.feed[].tags')))throw Error('paths: '+[...refused]);
        "#
    ));
}

#[test]
fn paginated_answers_keep_only_their_budgeted_readers() {
    let source = r#"type Page = { token: string?, title: string, count: number }
component App:
  resource feed = read(cursor)
    pages cursor: string
    next p => p.token
    limit 2
    as shape Page
  resource other = load(cursor)
    pages cursor: string
    next p => p.token
    limit 2
    as shape Page
  view:
    text "{feed.length} {other.length}"
"#;
    let compiled = contract::compile(source).unwrap();
    let plan = Plan::new(&compiled);
    assert!(!helpers(&plan).contains("const $read"));
}

#[test]
fn sibling_lists_share_readers_without_visiting_every_path() {
    let mut source = String::from("type T0 = { enabled: bool, name: string, id: number }\n");
    for level in 1..=31 {
        let below = level - 1;
        source += &format!("type T{level} = {{ first: T{below}[], last: T{below}[] }}\n");
    }
    source += "component App:\n  resource tree = load() as shape T31\n  view:\n    text tree.first.length.toString()\n";
    let (done, result) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let compiled = contract::compile(&source).unwrap();
        let plan = Plan::new(&compiled);
        done.send(helpers(&plan))
    });
    let script = result
        .recv_timeout(std::time::Duration::from_secs(30))
        .unwrap();
    assert_eq!(script.matches("const $read").count(), 31);
}
