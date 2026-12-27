//! The font files that an app declares, for all the text that Pango draws in the process.
//!
//! Labels, fields and the characters of a surface ask Fontconfig for a family by name. Fontconfig
//! has one configuration for a process, so the app's families enter it before the window opens.
use exact_plan::{Plan, StackMemberKind as Kind};
use gtk4::glib::markup_escape_text as escape;
use std::{
    ffi::{c_char, c_int, c_void, CString},
    fmt::Write,
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr,
};

#[link(name = "fontconfig")]
extern "C" {
    fn FcConfigCreate() -> *mut c_void;
    fn FcConfigParseAndLoadFromMemory(
        config: *mut c_void,
        rules: *const c_char,
        complain: c_int,
    ) -> c_int;
    fn FcConfigParseAndLoad(config: *mut c_void, file: *const c_char, complain: c_int) -> c_int;
    fn FcConfigBuildFonts(config: *mut c_void) -> c_int;
    fn FcConfigAppFontAddFile(config: *mut c_void, file: *const c_char) -> c_int;
    fn FcConfigSetCurrent(config: *mut c_void) -> c_int;
    fn FcConfigDestroy(config: *mut c_void);
}

/// Registers the fonts of the plan that the program opens. Their files are beside the program.
pub(super) fn load(plan: &Plan) -> Result<(), String> {
    let app = std::env::current_exe().map_err(|e| e.to_string())?;
    register(plan, app.parent().unwrap_or(&app))
}

/// Gives the process the families and the font stacks of `plan`, whose files are below `folder`.
/// Text falls back to the rest of its stack where a file is missing.
pub(super) fn register(plan: &Plan, folder: &Path) -> Result<(), String> {
    if plan.faces.is_empty() && plan.stacks.len() < Kind::ALL.len() {
        return Ok(());
    }
    let path = |source: &str| CString::new(folder.join(source).as_os_str().as_bytes());
    let faces = plan.faces.iter().map(|face| path(plan.str(face.source)));
    let faces: Vec<_> = faces.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    let rules = CString::new(rules(plan, folder)).map_err(|e| e.to_string())?;
    // SAFETY: every string outlives its call, and the configuration is this function's until
    // `FcConfigSetCurrent` takes a reference of its own.
    let added = unsafe {
        let config = FcConfigCreate();
        // A stack is replaced by its families before the system's rules look for aliases of them.
        let added = !config.is_null()
            && FcConfigParseAndLoadFromMemory(config, rules.as_ptr(), 1) != 0
            && FcConfigParseAndLoad(config, ptr::null(), 0) != 0
            && FcConfigBuildFonts(config) != 0;
        if added {
            for face in &faces {
                FcConfigAppFontAddFile(config, face.as_ptr());
            }
        }
        let added = added && FcConfigSetCurrent(config) != 0;
        if !config.is_null() {
            FcConfigDestroy(config);
        }
        added
    };
    added
        .then_some(())
        .ok_or_else(|| "Fontconfig could not load the app's fonts".into())
}

/// A bundled family also gets a name that no installed font has, which a request for the declared
/// name asks for first.
fn rules(plan: &Plan, folder: &Path) -> String {
    let mut out = String::from("<?xml version=\"1.0\"?><fontconfig>");
    let mut rule = |target: &str, (test, value): (&str, &str), mode: &str, names: &[String]| {
        write!(
            out,
            "<match target=\"{target}\"><test name=\"{test}\"><string>{}</string></test>\
             <edit name=\"family\" mode=\"{mode}\" binding=\"strong\">",
            escape(value)
        )
        .unwrap();
        for name in names {
            write!(out, "<string>{}</string>", escape(name)).unwrap();
        }
        out.push_str("</edit></match>");
    };
    for (index, stack) in plan.stacks.iter().enumerate() {
        let Some(name) = crate::shaped::stack(index as u16) else {
            continue;
        };
        let members = stack.members.iter().map(|id| plan.stack_member(id));
        let names = members.map(|member| match (member.kind, member.family) {
            (Kind::Family, Some(id)) => plan.str(plan.familie(id).name),
            (Kind::Serif | Kind::UiSerif, _) => "serif",
            (Kind::Monospace | Kind::UiMonospace, _) => "monospace",
            _ => "sans-serif",
        });
        let names: Vec<_> = names.map(str::to_owned).collect();
        rule("pattern", ("family", &name), "assign", &names);
    }
    for family in &plan.families {
        let name = plan.str(family.name);
        let bundled = [format!("-exact-{name}")];
        for face in family.faces.iter().map(|id| plan.face(id)) {
            let file = folder.join(plan.str(face.source));
            rule(
                "scan",
                ("file", &file.to_string_lossy()),
                "prepend",
                &bundled,
            );
        }
        rule("pattern", ("family", name), "prepend", &bundled);
    }
    out.push_str("</fontconfig>");
    out
}

/// The width of "HOME" at 20 px in a font map of its own, as a surface makes one.
#[cfg(test)]
pub(super) fn width(family: &str) -> i32 {
    use gtk4::pango::{self, prelude::FontMapExt};
    let context = pangocairo::FontMap::new().create_context();
    let layout = pango::Layout::new(&context);
    let mut font = pango::FontDescription::new();
    font.set_family(family);
    font.set_absolute_size(20. * f64::from(pango::SCALE));
    layout.set_font_description(Some(&font));
    layout.set_text("HOME");
    layout.pixel_size().0
}
