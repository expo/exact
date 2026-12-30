//! Generates `src/exact_blood_bridge.c` linking `app.blood` with Exact's C11 ABI
//! (`exact_blood_bridge.h`) and shared schema JSON tables (LLP 1279 D1, D4, D6).

use super::bld_ident;
use crate::direct::ExportDecl;
use crate::ir::{AppIr, DirectFnIr, DirectParamIr, DirectReturnIr};
use std::fmt::Write as _;

fn c_str_lit(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for b in s.as_bytes() {
        match *b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0x20..=0x7e => out.push(*b as char),
            other => {
                let _ = write!(out, "\\x{other:02x}");
            }
        }
    }
    out.push('"');
    out
}

pub(super) fn render_bridge_c(ir: &AppIr, export: &ExportDecl, schema_c: &str) -> String {
    let has_sources = !export.sources.is_empty();
    let mut out = String::from(
        "/* Generated Exact C bridge for app.blood (LLP 1279 D1, D4, D6). Do not edit. */\n\
         #include \"exact_blood_bridge.h\"\n\n",
    );
    out.push_str(schema_c);
    out.push_str(
        "static const exact_sch_table *exact_bld_schema_ptr_(void) { return &exact_bld_schema_; }\n\n",
    );

    if has_sources {
        out.push_str(
            "extern uint64_t exact_blood_entry_open(void);\n\
             extern void exact_blood_entry_close(uint64_t h);\n\
             extern bool exact_blood_entry_dispatch(\n\
             \x20   uint64_t box_h, uint64_t call_h,\n\
             \x20   const uint8_t *src, size_t n_src,\n\
             \x20   const uint8_t *data, size_t n_data,\n\
             \x20   const uint64_t *views, size_t n_views\n\
             );\n\
             extern void exact_blood_entry_http(\n\
             \x20   uint64_t box_h, uint64_t call_h, uint64_t tag, uint64_t ctx,\n\
             \x20   uint64_t rep_h, uint32_t status, bool ok\n\
             );\n\
             extern void exact_blood_entry_drop(uint64_t box_h, uint64_t tag, uint64_t ctx);\n\
             extern void exact_blood_entry_kept(\n\
             \x20   uint64_t box_h, uint64_t call_h, uint64_t tag, uint64_t ctx, uint64_t kept_h\n\
             );\n\n\
             static void exact_bld_dispatch_http_(\n\
             \x20   exact_bld_app_box_ *box, uint64_t call_h, uint64_t tag, uint64_t ctx,\n\
             \x20   uint64_t rep_h, uint32_t status, bool ok\n\
             ) {\n\
             \x20   if (!box || box->box_handle == 0 || box->trapped) return;\n\
             \x20   exact_blood_entry_http(box->box_handle, call_h, tag, ctx, rep_h, status, ok);\n\
             \x20   exact_bld_check_trap_(box);\n\
             }\n\
             static void exact_bld_dispatch_drop_(exact_bld_app_box_ *box, uint64_t tag, uint64_t ctx) {\n\
             \x20   if (!box || box->box_handle == 0 || box->trapped) return;\n\
             \x20   exact_blood_entry_drop(box->box_handle, tag, ctx);\n\
             \x20   exact_bld_check_trap_(box);\n\
             }\n\
             static void exact_bld_dispatch_kept_(\n\
             \x20   exact_bld_app_box_ *box, uint64_t call_h, uint64_t tag, uint64_t ctx, uint64_t kept_h\n\
             ) {\n\
             \x20   if (!box || box->box_handle == 0 || box->trapped) return;\n\
             \x20   exact_blood_entry_kept(box->box_handle, call_h, tag, ctx, kept_h);\n\
             \x20   exact_bld_check_trap_(box);\n\
             }\n\n\
             static void exact_bld_app_open_(void *app, exact_runtime *rt) {\n\
             \x20   (void)rt;\n\
             \x20   exact_bld_app_box_ *box = (exact_bld_app_box_ *)app;\n\
             \x20   box->box_handle = exact_blood_entry_open();\n\
             \x20   exact_bld_check_trap_(box);\n\
             }\n\
             static void exact_bld_app_close_(void *app) {\n\
             \x20   exact_bld_app_box_ *box = (exact_bld_app_box_ *)app;\n\
             \x20   if (box && box->box_handle != 0) {\n\
             \x20       exact_blood_entry_close(box->box_handle);\n\
             \x20       box->box_handle = 0;\n\
             \x20   }\n\
             }\n\
             static bool exact_bld_dispatch_(\n\
             \x20   void *app, exact_call *call, exact_str source,\n\
             \x20   exact_val_r *args, const exact_view *views, size_t view_count\n\
             ) {\n\
             \x20   exact_bld_app_box_ *box = (exact_bld_app_box_ *)app;\n\
             \x20   if (!box || box->box_handle == 0 || box->trapped) return false;\n\
             \x20   exact_runtime *rt = exact_call_runtime(call);\n\
             \x20   uint64_t *vhandles = view_count\n\
             \x20       ? (uint64_t *)exact_arena_alloc(rt, view_count * sizeof(uint64_t))\n\
             \x20       : NULL;\n\
             \x20   for (size_t i = 0; i < view_count; i++) {\n\
             \x20       exact_bld_view_slot_ *slot =\n\
             \x20           (exact_bld_view_slot_ *)exact_arena_alloc(rt, sizeof(exact_bld_view_slot_));\n\
             \x20       memset(slot, 0, sizeof(*slot));\n\
             \x20       slot->rt = rt;\n\
             \x20       slot->turn_seq = rt->turn_seq;\n\
             \x20       slot->view = views[i];\n\
             \x20       vhandles[i] = (uint64_t)(uintptr_t)slot;\n\
             \x20   }\n\
             \x20   bool ok = exact_blood_entry_dispatch(\n\
             \x20       box->box_handle,\n\
             \x20       (uint64_t)(uintptr_t)call,\n\
             \x20       (const uint8_t *)source.data, source.len,\n\
             \x20       args->data, args->len,\n\
             \x20       vhandles, view_count\n\
             \x20   );\n\
             \x20   exact_bld_check_trap_(box);\n\
             \x20   return ok;\n\
             }\n\n",
        );
    } else {
        out.push_str(
            "static void exact_bld_dispatch_http_(\n\
             \x20   exact_bld_app_box_ *a, uint64_t b, uint64_t c, uint64_t d, uint64_t e, uint32_t f, bool g\n\
             ) { (void)a; (void)b; (void)c; (void)d; (void)e; (void)f; (void)g; }\n\
             static void exact_bld_dispatch_drop_(exact_bld_app_box_ *a, uint64_t b, uint64_t c) {\n\
             \x20   (void)a; (void)b; (void)c;\n\
             }\n\
             static void exact_bld_dispatch_kept_(\n\
             \x20   exact_bld_app_box_ *a, uint64_t b, uint64_t c, uint64_t d, uint64_t e\n\
             ) { (void)a; (void)b; (void)c; (void)d; (void)e; }\n\n",
        );
    }

    out.push_str(
        "#ifdef __wasm__\n\
         static bool exact_bld_ctors_ran_ = false;\n\
         #endif\n\
         static void exact_bld_ensure_thread_(void) {\n\
         #ifdef __wasm__\n\
         \x20   if (!exact_bld_ctors_ran_) {\n\
         \x20       exact_bld_ctors_ran_ = true;\n\
         \x20       if (__wasm_call_ctors) __wasm_call_ctors();\n\
         \x20   }\n\
         #else\n\
         \x20   static _Thread_local bool entered = false;\n\
         \x20   if (!entered) {\n\
         \x20       entered = true;\n\
         \x20       (void)exact_blood_thread_enter();\n\
         \x20   }\n\
         #endif\n\
         }\n\n",
    );

    for f in &ir.direct_functions {
        emit_bridge_direct_c(&mut out, f);
    }

    let hooks_init = if has_sources {
        "{ sizeof(exact_bld_app_box_), exact_bld_app_open_, exact_bld_app_close_, exact_bld_dispatch_ }"
    } else {
        "{ 0u, NULL, NULL, NULL }"
    };
    let _ = writeln!(
        out,
        "static void *exact_bld_open_(const exact_host *host) {{\n\
         \x20   exact_bld_ensure_thread_();\n\
         \x20   exact_hooks_ h = {hooks_init};\n\
         \x20   return exact_rt_open_(host, h);\n\
         }}\n\
         static int32_t exact_bld_turn_(void *raw, const exact_batch *ev, exact_batch *w) {{\n\
         \x20   exact_bld_ensure_thread_();\n\
         \x20   exact_runtime *rt = (exact_runtime *)raw;\n\
         \x20   int32_t rc = exact_rt_turn_(raw, ev, w);\n\
         \x20   if (rc != 0) return rc;\n\
         \x20   if (rt && rt->app && ((exact_bld_app_box_ *)rt->app)->trapped) return 2;\n\
         \x20   return 0;\n\
         }}\n\
         static void exact_bld_release_(void *raw) {{ exact_rt_release_(raw); }}\n\
         static void exact_bld_close_(void *raw) {{\n\
         \x20   exact_bld_ensure_thread_();\n\
         \x20   exact_rt_close_(raw);\n\
         }}\n"
    );

    let n_src = export.sources.len();
    out.push_str("static const char *const exact_bld_sources_[] = { ");
    for (i, s) in export.sources.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&c_str_lit(s));
    }
    if n_src == 0 {
        out.push_str("NULL");
    }
    out.push_str(" };\n");

    let n_dir = ir.direct_functions.len();
    out.push_str("static const char *const exact_bld_fn_names_[] = { ");
    for (i, f) in ir.direct_functions.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&c_str_lit(&f.name));
    }
    if n_dir == 0 {
        out.push_str("NULL");
    }
    out.push_str(" };\n");

    out.push_str("static const char *const exact_bld_fn_digests_[] = { ");
    for (i, f) in ir.direct_functions.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&c_str_lit(&f.digest));
    }
    if n_dir == 0 {
        out.push_str("NULL");
    }
    out.push_str(" };\n");

    out.push_str("static const exact_direct_fn exact_bld_fn_ptrs_[] = { ");
    for (i, f) in ir.direct_functions.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "exact_bld_c_direct_{}", bld_ident(&f.name));
    }
    if n_dir == 0 {
        out.push_str("NULL");
    }
    out.push_str(" };\n\n");

    let _ = writeln!(
        out,
        "EXACT_EMIT_LIBRARY_NAMED_(\n\
         \x20   exact_bld_library_impl_,\n\
         \x20   exact_bld_open_, exact_bld_turn_, exact_bld_release_, exact_bld_close_,\n\
         \x20   exact_bld_sources_, {n_src}u,\n\
         \x20   exact_bld_fn_names_, exact_bld_fn_digests_, exact_bld_fn_ptrs_, {n_dir}u\n\
         );\n\n\
         uint64_t exact_bld_library_entry(uint64_t platform) {{\n\
         #ifdef __wasm__\n\
         \x20   (void)platform;\n\
         \x20   return (uint64_t)(uintptr_t)exact_wasm_library();\n\
         #else\n\
         \x20   return (uint64_t)(uintptr_t)exact_bld_library_impl_((const exact_platform *)(uintptr_t)platform);\n\
         #endif\n\
         }}\n"
    );

    out
}

fn emit_bridge_direct_c(out: &mut String, f: &DirectFnIr) {
    let fname = bld_ident(&f.name);
    let out_size: usize = match &f.ret {
        DirectReturnIr::Number => 8,
        DirectReturnIr::Bool => 1,
        DirectReturnIr::Record { layout, .. } => layout.size,
        DirectReturnIr::Table { .. } => 24,
    };

    let mut extern_params = Vec::new();
    for (i, p) in f.params.iter().enumerate() {
        match p {
            DirectParamIr::Number => extern_params.push(format!("double p{i}")),
            DirectParamIr::Bool => extern_params.push(format!("bool p{i}")),
            DirectParamIr::String => {
                extern_params.push(format!("const uint8_t *p{i}"));
                extern_params.push(format!("size_t n{i}"));
            }
            DirectParamIr::Table { .. } => {
                extern_params.push(format!("uint64_t p{i}_h"));
                extern_params.push(format!("uint32_t p{i}_n"));
            }
        }
    }
    extern_params.push("uint8_t *out_bytes".into());
    extern_params.push("size_t out_len".into());
    let _ = writeln!(
        out,
        "extern int32_t exact_blood_entry_direct_{fname}({});",
        extern_params.join(", ")
    );

    let _ = writeln!(
        out,
        "#ifdef __wasm__\n\
         __attribute__((export_name(\"exact_function_{}\")))\n\
         #endif\n\
         int32_t exact_bld_c_direct_{fname}(const exact_direct_arg *args, void *out) {{\n\
         \x20   if (!out) return EXACT_ERR_INVALID;\n\
         \x20   exact_bld_ensure_thread_();",
        f.name
    );
    if f.params.is_empty() {
        out.push_str("    (void)args;\n");
    } else {
        out.push_str("    if (!args) return EXACT_ERR_INVALID;\n");
    }

    let mut call_args = Vec::new();
    for (i, p) in f.params.iter().enumerate() {
        match p {
            DirectParamIr::Number => {
                let _ = writeln!(
                    out,
                    "    double a{i} = args[{i}].number;\n    if (!exact_is_finite_(a{i})) return EXACT_ERR_INVALID;"
                );
                call_args.push(format!("a{i}"));
            }
            DirectParamIr::Bool => {
                let _ = writeln!(out, "    bool a{i} = args[{i}].boolean != 0;");
                call_args.push(format!("a{i}"));
            }
            DirectParamIr::String => {
                let _ = writeln!(
                    out,
                    "    exact_bytes b{i} = args[{i}].bytes;\n\
                     \x20   if (b{i}.length > 0 && !b{i}.data) return EXACT_ERR_UTF8;\n\
                     \x20   if (!exact_utf8_valid_(b{i}.data, b{i}.length)) return EXACT_ERR_UTF8;"
                );
                call_args.push(format!("b{i}.data"));
                call_args.push(format!("b{i}.length"));
            }
            DirectParamIr::Table {
                schema_id,
                stride,
                has_null_mask,
                ..
            } => {
                let mask = if *has_null_mask { "true" } else { "false" };
                let _ = writeln!(
                    out,
                    "    exact_bld_view_slot_ slot{i};\n\
                     \x20   memset(&slot{i}, 0, sizeof(slot{i}));\n\
                     \x20   slot{i}.view = args[{i}].view;\n\
                     \x20   if (!exact_slab_header_open(slot{i}.view.bytes.data, slot{i}.view.bytes.length, slot{i}.view.bytes.length, {schema_id:#018x}ULL, {stride}u, {mask}, &slot{i}.hdr)) return EXACT_ERR_TABLE;\n\
                     \x20   slot{i}.base = slot{i}.view.bytes.data;\n\
                     \x20   slot{i}.opened = true;"
                );
                call_args.push(format!("(uint64_t)(uintptr_t)&slot{i}"));
                call_args.push(format!("(uint32_t)slot{i}.hdr.row_count"));
            }
        }
    }
    call_args.push("(uint8_t *)out".into());
    call_args.push(format!("{out_size}u"));

    let _ = writeln!(
        out,
        "    int32_t rc = exact_blood_entry_direct_{fname}({});\n\
         #ifndef __wasm__\n\
         \x20   if (exact_blood_last_trap_code() != 0) return EXACT_ERR_PANIC;\n\
         #endif\n\
         \x20   return rc;\n\
         }}\n",
        call_args.join(", ")
    );
}
