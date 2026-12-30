//! Dispatch and export macro emission for `exact_types` (`__exact_try_source!`,
//! `__exact_direct_fns!`, and `__exact_export!`).

use super::{inline_enum_values, is_app_source, rust_type_expr, EnumIndex};
use crate::direct::{AppDirectSurface, ExportDecl};
use crate::rust_naming::{field_name, type_name};
use exact_js_api::direct::{DirectParam, DirectReturn};
use exact_plan::{Plan, SourcesRow};
use exact_slab::flat_list_layout;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

pub(super) fn emit_export_macros(
    out: &mut String,
    whole: &Plan,
    dispatch: &Plan,
    enums: &EnumIndex<'_>,
    decl: &ExportDecl,
    direct: &AppDirectSurface,
) -> Result<(), String> {
    let active: BTreeMap<&str, &SourcesRow> = dispatch
        .sources
        .iter()
        .filter(|row| is_app_source(dispatch, dispatch.str(row.name)))
        .map(|row| (dispatch.str(row.name), row))
        .collect();

    let mut inactive: BTreeSet<String> = BTreeSet::new();
    for row in &whole.sources {
        let name = whole.str(row.name);
        if is_app_source(whole, name) && !active.contains_key(name) {
            inactive.insert(name.to_owned());
        }
    }
    for name in &decl.sources {
        if !active.contains_key(name.as_str()) {
            inactive.insert(name.clone());
        }
    }

    out.push_str("#[doc(hidden)]\n#[macro_export]\nmacro_rules! __exact_try_source {\n");
    for (&source_name, &row) in &active {
        emit_active_source_arm(out, dispatch, enums, source_name, row)?;
    }
    for source_name in &inactive {
        let method = field_name(source_name);
        writeln!(
            out,
            "    ({source_name} => $app:ty, $tok:ident, $_source:expr, $_this:expr, $_args:expr, $_tables:expr) => {{{{\n        \
                 #[allow(non_snake_case)]\n        \
                 let $tok = <$app>::{method};\n        \
                 let _ = $tok;\n        \
                 ::core::option::Option::None::<::exact_app::__private::Answering>\n    \
             }}}};"
        )
        .unwrap();
    }
    out.push_str(
        "    ($other:ident => $app:ty, $tok:ident, $_source:expr, $_this:expr, $_args:expr, $_tables:expr) => {{\n        \
             #[allow(non_snake_case)]\n        \
             let $tok = <$app>::$tok;\n        \
             let _ = $tok;\n        \
             ::core::option::Option::None::<::exact_app::__private::Answering>\n    \
         }};\n}\n\n",
    );

    emit_direct_macro(out, direct)?;

    out.push_str(
        "#[doc(hidden)]\n#[macro_export]\nmacro_rules! __exact_export {\n    \
             (direct: $($direct:ident),+ $(,)?) => {\n        \
                 const _: () = {\n            \
                     $crate::__exact_direct_fns!($($direct),+);\n            \
                     fn exact_app_library() -> *const ::exact_app::abi::Library {\n                \
                         static LIBRARY: ::std::sync::OnceLock<::exact_app::abi::Library> = ::std::sync::OnceLock::new();\n                \
                         LIBRARY.get_or_init(|| ::exact_app::__private::library::<::exact_app::__private::DirectOnly>(\n                    \
                             ::exact_app::__private::exports_with_functions(&[], __EXACT_DIRECT_DIGESTS),\n                    \
                             __EXACT_DIRECT_FUNCTIONS,\n                \
                         ))\n            \
                     }\n            \
                     #[cfg(not(target_arch = \"wasm32\"))]\n            \
                     #[no_mangle]\n            \
                     pub extern \"C\" fn exact_library_app(_: *const ::exact_app::abi::Platform) -> *const ::exact_app::abi::Library {\n                \
                         exact_app_library()\n            \
                     }\n            \
                     #[cfg(target_arch = \"wasm32\")]\n            \
                     ::exact_app::export_wasm!(::exact_app::__private::DirectOnly, exact_app_library);\n        \
                 };\n    \
             };\n    \
             ($app:ty : $($source:ident),* $(,)? ; $($direct:ident),+ $(,)?) => {\n        \
                 const _: () = {\n            \
                     #[derive(::core::default::Default)]\n            \
                     struct __ExactApp($app);\n            \
                     impl ::exact_app::__private::App for __ExactApp {\n                \
                         fn call(\n                    \
                             self: ::std::rc::Rc<Self>,\n                    \
                             source: &::core::primitive::str,\n                    \
                             mut args: ::std::vec::Vec<::exact_app::__private::Value>,\n                    \
                             mut tables: ::std::vec::Vec<::exact_app::__private::RawTable>,\n                \
                         ) -> ::exact_app::__private::Answering {\n                    \
                             let __this = self;\n                    \
                             $(\n                        \
                                 if let ::core::option::Option::Some(__ans) = $crate::__exact_try_source!(\n                            \
                                     $source => $app, $source, source, &__this, &mut args, &mut tables\n                        \
                                 ) {\n                            \
                                     return __ans;\n                        \
                                 }\n                    \
                             )*\n                    \
                             let __unknown = ::std::borrow::ToOwned::to_owned(source);\n                    \
                             ::std::boxed::Box::pin(async move {\n                        \
                                 ::core::result::Result::Err(::exact_app::Error::code(\"E_UNKNOWN\", __unknown))\n                    \
                             })\n                \
                         }\n            \
                     }\n            \
                     $crate::__exact_direct_fns!($($direct),+);\n            \
                     fn exact_app_library() -> *const ::exact_app::abi::Library {\n                \
                         static LIBRARY: ::std::sync::OnceLock<::exact_app::abi::Library> = ::std::sync::OnceLock::new();\n                \
                         LIBRARY.get_or_init(|| ::exact_app::__private::library::<__ExactApp>(\n                    \
                             ::exact_app::__private::exports_with_functions(&[$(::core::stringify!($source)),*], __EXACT_DIRECT_DIGESTS),\n                    \
                             __EXACT_DIRECT_FUNCTIONS,\n                \
                         ))\n            \
                     }\n            \
                     #[cfg(not(target_arch = \"wasm32\"))]\n            \
                     #[no_mangle]\n            \
                     pub extern \"C\" fn exact_library_app(_: *const ::exact_app::abi::Platform) -> *const ::exact_app::abi::Library {\n                \
                         exact_app_library()\n            \
                     }\n            \
                     #[cfg(target_arch = \"wasm32\")]\n            \
                     ::exact_app::export_wasm!(__ExactApp, exact_app_library);\n        \
                 };\n    \
             };\n    \
             ($app:ty : $($source:ident),+ $(,)?) => {\n        \
                 const _: () = {\n            \
                     #[derive(::core::default::Default)]\n            \
                     struct __ExactApp($app);\n            \
                     impl ::exact_app::__private::App for __ExactApp {\n                \
                         fn call(\n                    \
                             self: ::std::rc::Rc<Self>,\n                    \
                             source: &::core::primitive::str,\n                    \
                             mut args: ::std::vec::Vec<::exact_app::__private::Value>,\n                    \
                             mut tables: ::std::vec::Vec<::exact_app::__private::RawTable>,\n                \
                         ) -> ::exact_app::__private::Answering {\n                    \
                             let __this = self;\n                    \
                             $(\n                        \
                                 if let ::core::option::Option::Some(__ans) = $crate::__exact_try_source!(\n                            \
                                     $source => $app, $source, source, &__this, &mut args, &mut tables\n                        \
                                 ) {\n                            \
                                     return __ans;\n                        \
                                 }\n                    \
                             )*\n                    \
                             let __unknown = ::std::borrow::ToOwned::to_owned(source);\n                    \
                             ::std::boxed::Box::pin(async move {\n                        \
                                 ::core::result::Result::Err(::exact_app::Error::code(\"E_UNKNOWN\", __unknown))\n                    \
                             })\n                \
                         }\n            \
                     }\n            \
                     fn exact_app_library() -> *const ::exact_app::abi::Library {\n                \
                         static LIBRARY: ::std::sync::OnceLock<::exact_app::abi::Library> = ::std::sync::OnceLock::new();\n                \
                         LIBRARY.get_or_init(|| ::exact_app::__private::library::<__ExactApp>(\n                    \
                             ::exact_app::__private::exports(&[$(::core::stringify!($source)),*]),\n                    \
                             &[],\n                \
                         ))\n            \
                     }\n            \
                     #[cfg(not(target_arch = \"wasm32\"))]\n            \
                     #[no_mangle]\n            \
                     pub extern \"C\" fn exact_library_app(_: *const ::exact_app::abi::Platform) -> *const ::exact_app::abi::Library {\n                \
                         exact_app_library()\n            \
                     }\n            \
                     #[cfg(target_arch = \"wasm32\")]\n            \
                     ::exact_app::export_wasm!(__ExactApp, exact_app_library);\n        \
                 };\n    \
             };\n\
         }\n",
    );
    Ok(())
}

fn emit_active_source_arm(
    out: &mut String,
    plan: &Plan,
    enums: &EnumIndex<'_>,
    source_name: &str,
    row: &SourcesRow,
) -> Result<(), String> {
    let method = field_name(source_name);
    let returns_table = flat_list_layout(plan, row.ty).is_some();
    let ret_ty = if returns_table {
        let elem = plan.type_(row.ty).elem.ok_or("flat list missing elem")?;
        let rec_ty = rust_type_expr(plan, enums, elem, "$crate::")?;
        format!("::exact_app::Table<{rec_ty}>")
    } else {
        rust_type_expr(plan, enums, row.ty, "$crate::")?
    };
    let mut scalar_count = 0usize;
    let mut table_count = 0usize;
    let mut params = Vec::new();
    for (idx, pid) in row.params.iter().enumerate() {
        let pty = plan.source_params[pid.0 as usize].ty;
        if flat_list_layout(plan, pty).is_some() {
            let elem = plan.type_(pty).elem.ok_or("flat list missing elem")?;
            let rec_ty = rust_type_expr(plan, enums, elem, "$crate::")?;
            params.push((idx, format!("::exact_app::Table<{rec_ty}>"), true, pty));
            table_count += 1;
        } else {
            let rty = rust_type_expr(plan, enums, pty, "$crate::")?;
            params.push((idx, rty, false, pty));
            scalar_count += 1;
        }
    }

    writeln!(
        out,
        "    ({source_name} => $app:ty, $tok:ident, $source:expr, $this:expr, $args:expr, $tables:expr) => {{{{\n        \
             if $source == {source_name:?} {{\n            \
                 let __args = ::core::mem::take($args);\n            \
                 let __tables = ::core::mem::take($tables);\n            \
                 if __args.len() != {scalar_count}usize || __tables.len() != {table_count}usize {{\n                \
                     ::core::option::Option::Some(::std::boxed::Box::pin(async {{\n                    \
                         ::core::result::Result::Err(::exact_app::Error::code(\"E_ARGS\", \"wrong argument count for `{source_name}`\"))\n                \
                     }}) as ::exact_app::__private::Answering)\n            \
                 }} else {{"
    )
    .unwrap();

    if scalar_count > 0 {
        writeln!(out, "                let mut __args = __args.into_iter();").unwrap();
    }
    if table_count > 0 {
        writeln!(
            out,
            "                let mut __tables = __tables.into_iter();"
        )
        .unwrap();
    }
    let mut decode_ok = String::new();
    for (idx, rty, is_table, pty) in &params {
        if *is_table {
            writeln!(
                decode_ok,
                "                let __a{idx}: {rty} = match ::exact_app::Table::from_raw(__tables.next().unwrap()) {{\n                    \
                     ::core::result::Result::Ok(v) => v,\n                    \
                     ::core::result::Result::Err(err) => return ::std::boxed::Box::pin(async move {{ ::core::result::Result::Err(err) }}) as ::exact_app::__private::Answering,\n                \
                 }};"
            )
            .unwrap();
        } else if let Some((allowed, optional)) = inline_enum_values(plan, enums, *pty) {
            let check = if optional {
                format!(
                    "if let ::core::option::Option::Some(ref s) = v {{ if !{allowed:?}.contains(&s.as_str()) {{ return ::std::boxed::Box::pin(async {{ ::core::result::Result::Err(::exact_app::Error::code(\"E_ARGS\", \"bad enum argument for `{source_name}`\")) }}); }} }}"
                )
            } else {
                format!(
                    "if !{allowed:?}.contains(&v.as_str()) {{ return ::std::boxed::Box::pin(async {{ ::core::result::Result::Err(::exact_app::Error::code(\"E_ARGS\", \"bad enum argument for `{source_name}`\")) }}); }}"
                )
            };
            writeln!(
                decode_ok,
                "                let __a{idx}: {rty} = match <{rty} as ::exact_app::__private::ContractValue>::from_value(&__args.next().unwrap()) {{\n                    \
                     ::core::option::Option::Some(v) => {{ {check} v }}\n                    \
                     ::core::option::Option::None => return ::std::boxed::Box::pin(async {{\n                        \
                         ::core::result::Result::Err(::exact_app::Error::code(\"E_ARGS\", \"wrong argument type for `{source_name}`\"))\n                    \
                     }}) as ::exact_app::__private::Answering,\n                \
                 }};"
            )
            .unwrap();
        } else {
            writeln!(
                decode_ok,
                "                let __a{idx}: {rty} = match <{rty} as ::exact_app::__private::ContractValue>::from_value(&__args.next().unwrap()) {{\n                    \
                     ::core::option::Option::Some(v) => v,\n                    \
                     ::core::option::Option::None => return ::std::boxed::Box::pin(async {{\n                        \
                         ::core::result::Result::Err(::exact_app::Error::code(\"E_ARGS\", \"wrong argument type for `{source_name}`\"))\n                    \
                     }}) as ::exact_app::__private::Answering,\n                \
                 }};"
            )
            .unwrap();
        }
    }
    out.push_str(&decode_ok);

    let sig_params: String = params
        .iter()
        .map(|(idx, rty, _, _)| format!(", __a{idx}: {rty}"))
        .collect();
    let call_args: String = params
        .iter()
        .map(|(idx, _, _, _)| format!(", __a{idx}"))
        .collect();
    // Binding `$tok` keeps rustc's error span on the source name in `exact_app::export!` in `app.rs`.
    let method_call = if method == source_name {
        match params.len() {
            0 => "let $tok = __app; let $tok = $tok.$tok(); $tok".to_owned(),
            1 => "let $tok = __a0; let $tok = __app.$tok($tok); $tok".to_owned(),
            n => {
                let tuple = (0..n)
                    .map(|i| format!("__a{i}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let fields = (0..n)
                    .map(|i| format!("$tok.{i}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("let $tok = ({tuple}); let $tok = __app.$tok({fields}); $tok")
            }
        }
    } else {
        match params.len() {
            0 => format!("let $tok = __app; let $tok = $tok.{method}(); $tok"),
            1 => format!("let $tok = __a0; let $tok = __app.{method}($tok); $tok"),
            n => {
                let tuple = (0..n)
                    .map(|i| format!("__a{i}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let fields = (0..n)
                    .map(|i| format!("$tok.{i}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("let $tok = ({tuple}); let $tok = __app.{method}({fields}); $tok")
            }
        }
    };

    let answer_expr = if returns_table {
        "::exact_app::__private::Answer::Table(__ans.into_answer())"
    } else {
        "::exact_app::__private::Answer::Value(::exact_app::__private::ContractValue::to_value(&__ans))"
    };

    writeln!(
        out,
        "                #[allow(non_snake_case)]\n                \
             fn __call<'__a>(__app: &'__a $app{sig_params}) -> impl ::core::future::Future<Output = ::core::result::Result<{ret_ty}, ::exact_app::Error>> + '__a {{\n                    \
                 {method_call}\n                \
             }}\n                \
             let __app = ::std::rc::Rc::clone($this);\n                \
             ::core::option::Option::Some(::std::boxed::Box::pin(async move {{\n                    \
                 let __ans = __call(&__app.0{call_args}).await?;\n                    \
                 ::core::result::Result::Ok({answer_expr})\n                \
             }}) as ::exact_app::__private::Answering)\n            \
         }}\n        \
     }} else {{\n            \
         ::core::option::Option::None\n        \
     }}\n    }}}};"
    )
    .unwrap();
    Ok(())
}

fn emit_direct_macro(out: &mut String, surface: &AppDirectSurface) -> Result<(), String> {
    out.push_str("#[doc(hidden)]\n#[macro_export]\nmacro_rules! __exact_direct_fns {\n");
    if surface.functions.is_empty() {
        out.push_str(
            "    ($($direct:ident),*) => {\n        \
                 const __EXACT_DIRECT_DIGESTS: &[(&::core::primitive::str, &::core::primitive::str)] = &[];\n        \
                 const __EXACT_DIRECT_FUNCTIONS: &[::exact_app::__private::Function] = &[];\n    \
             };\n}\n\n",
        );
        return Ok(());
    }

    let mut wrappers = String::new();
    let mut fn_ptrs = String::new();
    let mut digests = String::new();
    for ((func, &is_fallible), owned_params) in surface
        .functions
        .iter()
        .zip(&surface.fallible)
        .zip(&surface.owned_table_params)
    {
        let name = &func.name;
        let (ret_ty, write_out) = match &func.ret {
            DirectReturn::Number => (
                "::core::primitive::f64".to_owned(),
                "unsafe { out.cast::<::core::primitive::f64>().write(v) }".to_owned(),
            ),
            DirectReturn::Bool => (
                "::core::primitive::bool".to_owned(),
                "unsafe { out.cast::<::core::primitive::bool>().write(v) }".to_owned(),
            ),
            DirectReturn::Record { name, .. } => {
                let ty = format!("$crate::{}", type_name(name));
                (
                    ty.clone(),
                    format!("unsafe {{ out.cast::<{ty}>().write(v) }}"),
                )
            }
            DirectReturn::Table(s) => {
                let ty = format!("::exact_app::Table<$crate::{}>", type_name(&s.name));
                (
                    ty,
                    "unsafe { out.cast::<::exact_app::abi::View>().write(v.into_direct_view()) }"
                        .to_owned(),
                )
            }
        };
        let fn_ret = if is_fallible {
            format!("::core::result::Result<{ret_ty}, ::core::primitive::i32>")
        } else {
            ret_ty.clone()
        };
        let (mut lts, mut param_tys, mut reads) = (Vec::new(), Vec::new(), String::new());
        for (i, p) in func.params.iter().enumerate() {
            match p {
                DirectParam::Table(s) => {
                    let rname = type_name(&s.name);
                    if owned_params.get(i).copied().unwrap_or(false) {
                        param_tys.push(format!("::exact_app::Table<$crate::{rname}>"));
                        writeln!(
                            reads,
                            "                let a{i} = unsafe {{ ::exact_app::Table::<$crate::{rname}>::from_direct(&(*args.add({i})).view) }}?;"
                        )
                        .unwrap();
                    } else {
                        let lt = format!("'a{}", lts.len());
                        param_tys.push(format!("::exact_app::Rows<{lt}, $crate::{rname}>"));
                        lts.push(lt);
                        writeln!(
                            reads,
                            "                let a{i} = unsafe {{ ::exact_app::Rows::<$crate::{rname}>::open_direct(&(*args.add({i})).view) }}?;"
                        )
                        .unwrap();
                    }
                }
                DirectParam::Number => {
                    param_tys.push("::core::primitive::f64".into());
                    writeln!(
                        reads,
                        "                let a{i} = unsafe {{ (*args.add({i})).number }};"
                    )
                    .unwrap();
                }
                DirectParam::Bool => {
                    param_tys.push("::core::primitive::bool".into());
                    writeln!(
                        reads,
                        "                let a{i} = unsafe {{ (*args.add({i})).boolean != 0 }};"
                    )
                    .unwrap();
                }
                DirectParam::String => {
                    let lt = format!("'a{}", lts.len());
                    param_tys.push(format!("&{lt} ::core::primitive::str"));
                    lts.push(lt);
                    writeln!(
                        reads,
                        "                let a{i} = unsafe {{ ::exact_app::slab::read_str_arg(&(*args.add({i})).bytes) }}?;"
                    )
                    .unwrap();
                }
            }
        }
        let for_lt = if lts.is_empty() {
            String::new()
        } else {
            format!("for<{}> ", lts.join(", "))
        };
        let null_check = if func.params.is_empty() {
            "out.is_null()"
        } else {
            "args.is_null() || out.is_null()"
        };
        let call_args = (0..func.params.len())
            .map(|i| format!("a{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let call = if is_fallible {
            format!("{name}({call_args})")
        } else {
            format!("::core::result::Result::Ok({name}({call_args}))")
        };
        writeln!(
            wrappers,
            "        unsafe extern \"C\" fn __exact_direct_{name}(args: *const ::exact_app::abi::DirectArg, out: *mut ::core::ffi::c_void) -> ::core::primitive::i32 {{\n            \
                 let _sig: {for_lt}fn({}) -> {fn_ret} = {name};\n            \
                 if {null_check} {{ return ::exact_app::slab::ERR_INVALID; }}\n            \
                 match ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(|| -> ::core::result::Result<{ret_ty}, ::core::primitive::i32> {{\n{reads}                {call}\n            }})) {{\n                \
                     ::core::result::Result::Ok(::core::result::Result::Ok(v)) => {{ {write_out}; 0 }}\n                \
                     ::core::result::Result::Ok(::core::result::Result::Err(c)) => if c == 0 {{ 1 }} else {{ c }},\n                \
                     ::core::result::Result::Err(payload) => {{ ::core::mem::forget(payload); ::exact_app::slab::ERR_PANIC }}\n            \
                 }}\n        \
             }}\n        \
             #[cfg(target_arch = \"wasm32\")]\n        \
             #[no_mangle]\n        \
             pub unsafe extern \"C\" fn exact_function_{name}(args: *const ::exact_app::abi::DirectArg, out: *mut ::core::ffi::c_void) -> ::core::primitive::i32 {{\n            \
                 unsafe {{ __exact_direct_{name}(args, out) }}\n        \
             }}",
            param_tys.join(", ")
        )
        .unwrap();
        writeln!(
            fn_ptrs,
            "            ::exact_app::__private::Function(__exact_direct_{name} as ::exact_app::abi::DirectFn as *const ::core::ffi::c_void),"
        )
        .unwrap();
        write!(digests, "({:?}, {:?}), ", name, func.digest()).unwrap();
    }

    writeln!(
        out,
        "    ($($direct:ident),+) => {{\n{wrappers}\n        \
             const __EXACT_DIRECT_DIGESTS: &[(&::core::primitive::str, &::core::primitive::str)] = &[{digests}];\n        \
             static __EXACT_DIRECT_FUNCTIONS_DATA: [::exact_app::__private::Function; {}] = [\n{fn_ptrs}        ];\n        \
             const __EXACT_DIRECT_FUNCTIONS: &[::exact_app::__private::Function] = &__EXACT_DIRECT_FUNCTIONS_DATA;\n    \
         }};\n}}\n",
        surface.functions.len()
    )
    .unwrap();
    Ok(())
}
