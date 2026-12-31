//! Flat IBSL v1 table record and `RowSchema<T>` code generation for `ExactTypes.kt` (LLP 1279 D4, D6).

use crate::codegen_kotlin::{kt_default_expr, kt_ident, kt_str, kt_type, raw_ident};
use crate::ir::{RecordIr, TableIr, TypeRef};
use exact_slab::ColKind;
use std::fmt::Write as _;

pub(crate) fn emit_table_record_body(
    out: &mut String,
    r: &RecordIr,
    tbl: &TableIr,
    ty: &str,
    enum_lookup: &dyn Fn(&str, &str) -> String,
) {
    let _ = writeln!(out, "class {ty} {{");
    out.push_str("    private val _exactSrc: SlabSource?\n    private val _exactRowOff: Int\n");
    for col in &tbl.columns {
        let f = &r.fields[col.field_index];
        let kty = kt_type(&f.ty);
        let idx = col.field_index;
        match col.kind {
            ColKind::Str if col.nullable => {
                let _ = writeln!(out, "    private var _f{idx}: Any?");
            }
            ColKind::Str => {
                let _ = writeln!(out, "    private var _f{idx}: {kty}?");
            }
            _ => {
                let _ = writeln!(out, "    private val _f{idx}: {kty}");
            }
        }
    }

    // Internal slab-backed constructor (invoked by `companion object.readRow`).
    out.push_str(
        "    private constructor(_exactSrcArg: SlabSource, _exactRowOffArg: Int) {\n\
         \x20       _exactSrc = _exactSrcArg\n\
         \x20       _exactRowOff = _exactRowOffArg\n",
    );
    for col in &tbl.columns {
        let idx = col.field_index;
        let init = match col.kind {
            ColKind::F64 => {
                if col.nullable {
                    "null"
                } else {
                    "0.0"
                }
            }
            ColKind::Bool => {
                if col.nullable {
                    "null"
                } else {
                    "false"
                }
            }
            ColKind::Str => {
                if col.nullable {
                    "SlabUnset"
                } else {
                    "null"
                }
            }
            _ => "null",
        };
        let _ = writeln!(out, "        _f{idx} = {init}");
    }
    out.push_str("    }\n");

    // Public owned constructor with Contract defaults.
    let mut ctor_params = Vec::with_capacity(r.fields.len());
    for f in &r.fields {
        let kf = kt_ident(&f.name);
        let kty = kt_type(&f.ty);
        if let Some(def) = &f.default {
            ctor_params.push(format!(
                "{kf}: {kty} = {}",
                kt_default_expr(def, enum_lookup)
            ));
        } else if matches!(f.ty, TypeRef::Option(_)) {
            ctor_params.push(format!("{kf}: {kty} = null"));
        } else {
            ctor_params.push(format!("{kf}: {kty}"));
        }
    }
    let _ = writeln!(
        out,
        "    constructor({}) {{\n\
         \x20       _exactSrc = null\n\
         \x20       _exactRowOff = 0",
        ctor_params.join(", ")
    );
    for (idx, f) in r.fields.iter().enumerate() {
        let _ = writeln!(out, "        _f{idx} = {}", kt_ident(&f.name));
    }
    out.push_str("    }\n");

    // Lazy property getters reading directly from the slab (caching decoded strings/enums).
    for col in &tbl.columns {
        let f = &r.fields[col.field_index];
        let kf = kt_ident(&f.name);
        let kty = kt_type(&f.ty);
        let off = col.offset;
        let idx = col.field_index;
        match col.kind {
            ColKind::F64 => {
                if col.nullable {
                    let _ = writeln!(
                        out,
                        "    val {kf}: Double? get() {{ val _s = _exactSrc ?: return _f{idx}; _s.checkValid(); return if (slabIsNull(_s.access, _exactRowOff, {idx})) null else _s.access.getDoubleLE(_exactRowOff + {off}) }}"
                    );
                } else {
                    let _ = writeln!(
                        out,
                        "    val {kf}: Double get() {{ val _s = _exactSrc ?: return _f{idx}; _s.checkValid(); return _s.access.getDoubleLE(_exactRowOff + {off}) }}"
                    );
                }
            }
            ColKind::Bool => {
                if col.nullable {
                    let _ = writeln!(
                        out,
                        "    val {kf}: Boolean? get() {{ val _s = _exactSrc ?: return _f{idx}; _s.checkValid(); return if (slabIsNull(_s.access, _exactRowOff, {idx})) null else (_s.access.getIntLE(_exactRowOff + {off}) != 0) }}"
                    );
                } else {
                    let _ = writeln!(
                        out,
                        "    val {kf}: Boolean get() {{ val _s = _exactSrc ?: return _f{idx}; _s.checkValid(); return _s.access.getIntLE(_exactRowOff + {off}) != 0 }}"
                    );
                }
            }
            ColKind::Str => {
                if let Some(en) = &col.string_enum {
                    let ety = kt_ident(en);
                    if col.nullable {
                        let _ = writeln!(
                            out,
                            "    val {kf}: {ety}? get() {{ val _c = _f{idx}; if (_c !== SlabUnset) return _c as {ety}?; val _s = _exactSrc!!; _s.checkValid(); val _v = if (slabIsNull(_s.access, _exactRowOff, {idx})) null else ({ety}.fromRaw(slabReadString(_s.access, _exactRowOff, _s.poolOffset, _s.poolLen, {off})) ?: {ety}.defaultValue); _f{idx} = _v; return _v }}"
                        );
                    } else {
                        let _ = writeln!(
                            out,
                            "    val {kf}: {ety} get() {{ val _c = _f{idx}; if (_c != null) return _c; val _s = _exactSrc!!; _s.checkValid(); val _v = {ety}.fromRaw(slabReadString(_s.access, _exactRowOff, _s.poolOffset, _s.poolLen, {off})) ?: {ety}.defaultValue; _f{idx} = _v; return _v }}"
                        );
                    }
                } else if col.nullable {
                    let _ = writeln!(
                        out,
                        "    val {kf}: {kty} get() {{ val _c = _f{idx}; if (_c !== SlabUnset) return _c as {kty}; val _s = _exactSrc!!; _s.checkValid(); val _v = if (slabIsNull(_s.access, _exactRowOff, {idx})) null else slabReadString(_s.access, _exactRowOff, _s.poolOffset, _s.poolLen, {off}); _f{idx} = _v; return _v }}"
                    );
                } else {
                    let raw_f = raw_ident(&f.name);
                    let _ = writeln!(
                        out,
                        "    val {kf}: {kty} get() {{ val _c = _f{idx}; if (_c != null) return _c; val _s = _exactSrc!!; _s.checkValid(); val _v = slabReadString(_s.access, _exactRowOff, _s.poolOffset, _s.poolLen, {off}); _f{idx} = _v; return _v }}\n\
                         \x20   val {raw_f}ByteLength: Int get() {{ val _s = _exactSrc; if (_s != null && _f{idx} == null) {{ _s.checkValid(); return slabReadStringLength(_s.access, _exactRowOff, {off}) }}; return utf8ByteLength({kf}) }}\n\
                         \x20   fun {raw_f}ByteAt(_exactIdx: Int): Byte {{ val _s = _exactSrc; if (_s != null && _f{idx} == null) {{ _s.checkValid(); return slabReadStringByte(_s.access, _exactRowOff, _s.poolOffset, _s.poolLen, {off}, _exactIdx) }}; return {kf}.encodeToByteArray()[_exactIdx] }}"
                    );
                }
            }
            _ => {}
        }
    }

    let copy_params: Vec<String> = r
        .fields
        .iter()
        .map(|f| {
            format!(
                "{}: {} = this.{}",
                kt_ident(&f.name),
                kt_type(&f.ty),
                kt_ident(&f.name)
            )
        })
        .collect();
    let named_args: Vec<String> = r
        .fields
        .iter()
        .map(|f| {
            let kf = kt_ident(&f.name);
            format!("{kf} = {kf}")
        })
        .collect();
    let _ = writeln!(
        out,
        "    fun toOwned(): {ty} = if (_exactSrc == null) this else {ty}({})",
        named_args.join(", ")
    );
    let _ = writeln!(
        out,
        "    fun copy({}): {ty} = {ty}({})",
        copy_params.join(", "),
        named_args.join(", ")
    );
    for (i, f) in r.fields.iter().enumerate() {
        let _ = writeln!(
            out,
            "    operator fun component{}(): {} = {}",
            i + 1,
            kt_type(&f.ty),
            kt_ident(&f.name)
        );
    }
    let eq_expr = if r.fields.is_empty() {
        "true".to_owned()
    } else {
        r.fields
            .iter()
            .map(|f| {
                let kf = kt_ident(&f.name);
                format!("this.{kf} == _exactOther.{kf}")
            })
            .collect::<Vec<_>>()
            .join(" && ")
    };
    let _ = writeln!(
        out,
        "    override fun equals(_exactOther: Any?): Boolean = this === _exactOther || (_exactOther is {ty} && {eq_expr})"
    );
    out.push_str("    override fun hashCode(): Int {\n        var _exactHash = 0\n");
    for f in &r.fields {
        let kf = kt_ident(&f.name);
        let _ = writeln!(
            out,
            "        _exactHash = 31 * _exactHash + ({kf}?.hashCode() ?: 0)"
        );
    }
    out.push_str("        return _exactHash\n    }\n");
    let to_str_parts: Vec<String> = r
        .fields
        .iter()
        .map(|f| format!("{}=${{{}}}", f.name, kt_ident(&f.name)))
        .collect();
    let _ = writeln!(
        out,
        "    override fun toString(): String = \"{}({})\"\n",
        r.name,
        to_str_parts.join(", ")
    );
}

pub(crate) fn emit_row_schema_impl(out: &mut String, r: &RecordIr, tbl: &TableIr) {
    let ty = kt_ident(&r.name);
    let schema_signed = tbl.schema_id as i64;
    let _ = writeln!(
        out,
        "\n        override val contractName: String = {}\n\
         \x20       override val schemaId: Long = {schema_signed}L\n\
         \x20       override val rowStride: Int = {}\n\
         \x20       override val hasNullMask: Boolean = {}\n\
         \x20       override fun readRow(source: SlabSource, rowOffset: Int): {ty} = {ty}(source, rowOffset)\n\
         \x20       override fun toOwned(row: {ty}): {ty} = row.toOwned()",
        kt_str(&r.name),
        tbl.stride,
        if tbl.has_null_mask { "true" } else { "false" }
    );

    let mut byte_terms = Vec::new();
    for col in &tbl.columns {
        if col.kind != ColKind::Str {
            continue;
        }
        let kf = kt_ident(&r.fields[col.field_index].name);
        let idx = col.field_index;
        let off = col.offset;
        if col.string_enum.is_some() {
            if col.nullable {
                byte_terms.push(format!(
                    "(row.{kf}?.let {{ utf8ByteLength(it.rawValue) }} ?: 0)"
                ));
            } else {
                byte_terms.push(format!("utf8ByteLength(row.{kf}.rawValue)"));
            }
        } else if col.nullable {
            byte_terms.push(format!(
                "(row._exactSrc?.let {{ _s -> if (row._f{idx} === SlabUnset) {{ _s.checkValid(); if (slabIsNull(_s.access, row._exactRowOff, {idx})) 0 else slabReadStringLength(_s.access, row._exactRowOff, {off}) }} else (row._f{idx} as String?)?.let {{ utf8ByteLength(it) }} ?: 0 }} ?: (row.{kf}?.let {{ utf8ByteLength(it) }} ?: 0))"
            ));
        } else {
            byte_terms.push(format!(
                "(row._exactSrc?.let {{ _s -> if (row._f{idx} == null) {{ _s.checkValid(); slabReadStringLength(_s.access, row._exactRowOff, {off}) }} else utf8ByteLength(row._f{idx}!!) }} ?: utf8ByteLength(row.{kf}))"
            ));
        }
    }
    let byte_expr = if byte_terms.is_empty() {
        "0".to_owned()
    } else {
        byte_terms.join(" + ")
    };
    let _ = writeln!(
        out,
        "        override fun utf8ByteCount(row: {ty}): Int = {byte_expr}"
    );

    let _ = writeln!(
        out,
        "        override fun writeRow(row: {ty}, writer: SlabRowWriter) {{"
    );
    for col in &tbl.columns {
        let kf = kt_ident(&r.fields[col.field_index].name);
        let off = col.offset;
        let idx = col.field_index;
        match col.kind {
            ColKind::F64 => {
                if col.nullable {
                    let _ = writeln!(
                        out,
                        "            val v{idx} = row.{kf}; if (v{idx} != null) writer.writeDouble({off}, v{idx}) else writer.setNull({idx})"
                    );
                } else {
                    let _ = writeln!(out, "            writer.writeDouble({off}, row.{kf})");
                }
            }
            ColKind::Bool => {
                if col.nullable {
                    let _ = writeln!(
                        out,
                        "            val v{idx} = row.{kf}; if (v{idx} != null) writer.writeBool({off}, v{idx}) else writer.setNull({idx})"
                    );
                } else {
                    let _ = writeln!(out, "            writer.writeBool({off}, row.{kf})");
                }
            }
            ColKind::Str => {
                if col.string_enum.is_some() {
                    if col.nullable {
                        let _ = writeln!(
                            out,
                            "            val v{idx} = row.{kf}; if (v{idx} != null) writer.writeString({off}, v{idx}.rawValue) else writer.setNull({idx})"
                        );
                    } else {
                        let _ = writeln!(
                            out,
                            "            writer.writeString({off}, row.{kf}.rawValue)"
                        );
                    }
                } else if col.nullable {
                    let _ = writeln!(
                        out,
                        "            val _s{idx} = row._exactSrc; if (_s{idx} != null && row._f{idx} === SlabUnset) {{ _s{idx}.checkValid(); if (slabIsNull(_s{idx}.access, row._exactRowOff, {idx})) writer.setNull({idx}) else writer.copySlabString({off}, _s{idx}.access, row._exactRowOff, _s{idx}.poolOffset, _s{idx}.poolLen, {off}) }} else {{ val v{idx} = row.{kf}; if (v{idx} != null) writer.writeString({off}, v{idx}) else writer.setNull({idx}) }}"
                    );
                } else {
                    let _ = writeln!(
                        out,
                        "            val _s{idx} = row._exactSrc; if (_s{idx} != null && row._f{idx} == null) {{ _s{idx}.checkValid(); writer.copySlabString({off}, _s{idx}.access, row._exactRowOff, _s{idx}.poolOffset, _s{idx}.poolLen, {off}) }} else {{ writer.writeString({off}, row.{kf}) }}"
                    );
                }
            }
            _ => {}
        }
    }
    out.push_str("        }\n");
}
