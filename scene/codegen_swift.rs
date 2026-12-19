//! Generate both Swift revision scans from the catalogue's table and array numbers.
use super::*;

pub fn node_ids(table: &Value, swift: &mut String) {
    let (mut presented, mut raising) = (0, 0);
    let (mut cases, mut overflow) = (String::new(), String::new());
    let mut removals = Vec::new();
    for (index, row) in list(&table["tables"]).iter().enumerate() {
        let is_presented = row["presented"] == true;
        let raises = raises_tier(row);
        if s(row) == "Node" || !(is_presented || raises) {
            continue;
        }
        let name = s(row);
        let field = &list(&row["fields"])[0];
        assert!(
            field[0] == "node" && field[1] == "u32",
            "{name} must start with a u32 node ID for Swift revision scans"
        );
        if is_presented {
            presented |= table_bit(index);
        }
        if raises {
            raising |= table_bit(index);
            removals.push(format!("SceneTable.{}.rawValue", name.to_lowercase()));
        }
        let array = s(&row["rows"]).replace('_', "");
        let read = format!("collect(.{array}, MemoryLayout<ExactScene{name}>.stride)");
        // Bit 63 covers several tables, each with its own presentation and tier rules.
        match (index, is_presented, raises) {
            (0..63, _, _) => w!(cases, "            case {index}: {read}\n"),
            (_, true, true) => w!(overflow, "                {read}\n"),
            (_, _, _) => w!(overflow, "                if raising == {raises} {{ {read} }}\n"),
        }
    }
    if !overflow.is_empty() {
        w!(cases, "            case 63:\n{overflow}");
    }
    let removals = removals.join(", ");
    w!(
        swift,
        r#"private struct SceneNodeRows {{
    let base: UnsafeRawPointer
    let count: Int
    let stride: Int

    func copy(into dst: inout UnsafeMutablePointer<UInt32>) {{
        var src = base
        for _ in 0..<count {{
            dst.initialize(to: src.load(as: UInt32.self))
            dst += 1
            src += stride
        }}
    }}
}}
extension SceneRevision {{
    var presented: [UInt32] {{ nodeIDs(tableMask & 0x{presented:x}, raising: false) }}
    /// A removal can lower the tier even when the revision has no upserts.
    var raising: [UInt32] {{ nodeIDs(tableMask & 0x{raising:x}, raising: true) }}

    private func nodeIDs(_ active: UInt64, raising: Bool) -> [UInt32] {{
        guard active != 0 else {{ return [] }}
        // The revision owns every slice until release. Keep the common single slice on the stack.
        var first: SceneNodeRows?
        var rest: [SceneNodeRows] = []
        var total = 0
        func collect(_ array: SceneArray, _ stride: Int) {{
            var count = 0
            guard let base = rows(array, &count), count > 0 else {{ return }}
            let slice = SceneNodeRows(base: base, count: count, stride: stride)
            if first == nil {{ first = slice }} else {{ rest.append(slice) }}
            total += count
        }}
        var bits = active
        while bits != 0 {{
            let bit = bits.trailingZeroBitCount
            bits &= bits - 1
            switch bit {{
{cases}            default: break
            }}
        }}
        func raisesTier(_ table: UInt32) -> Bool {{
            switch table {{
            case {removals}: return true
            default: return false
            }}
        }}
        let removed = raising ? removals : UnsafeBufferPointer(start: nil, count: 0)
        let upserts = total
        for row in removed where raisesTier(row.table) {{ total += 1 }}
        guard total > 0 else {{ return [] }}
        return Array(unsafeUninitializedCapacity: total) {{ buffer, initialized in
            var dst = buffer.baseAddress!
            first?.copy(into: &dst)
            for slice in rest {{ slice.copy(into: &dst) }}
            if total > upserts {{
                for row in removed where raisesTier(row.table) {{
                    dst.initialize(to: UInt32(truncatingIfNeeded: row.key))
                    dst += 1
                }}
            }}
            initialized = total
        }}
    }}
}}
"#
    );
}
