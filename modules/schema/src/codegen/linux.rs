//! Typed GTK child bindings for local Linux modules (LLP 1231.000 D29).
use super::*;

pub(super) fn results(schema: &ModuleSchema, out: &mut String) -> Result<(), String> {
    let mut emitted = BTreeSet::new();
    for op in &schema.operations {
        let TypeRef::Named { name } = &op.result else {
            continue;
        };
        if !emitted.insert(name) {
            continue;
        }
        let shape = schema
            .shapes
            .iter()
            .find(|s| s.name == *name)
            .ok_or_else(|| format!("unsupported Linux result {name}"))?;
        writeln!(
            out,
            "impl From<{name}> for Json {{ fn from(reply: {name}) -> Self {{"
        )
        .unwrap();
        out.push_str("let mut record = Json::Object(Default::default());\n");
        for f in &shape.fields {
            if f.optional
                || !matches!(
                    f.ty,
                    TypeRef::Bool | TypeRef::String { .. } | TypeRef::Float { .. }
                )
            {
                return Err(format!("unsupported Linux result field {name}.{}", f.name));
            }
            writeln!(
                out,
                "record[{:?}] = Json::from(reply.{});",
                f.name,
                snake_ident(&f.name)
            )
            .unwrap();
        }
        out.push_str("record\n} }\n");
    }
    Ok(())
}

pub(super) fn emit(schema: &ModuleSchema, out: &mut String) -> Result<(), String> {
    let mut registry = String::new();
    for view in &schema.views {
        if !view.grants.is_empty() || !view.commands.is_empty() {
            return Err(format!(
                "Linux view {} cannot use grants or commands",
                view.name
            ));
        }
        let tag = crate::local::view_tag(&schema.package_id, &view.name);
        let module = snake_slug(&view.name);
        let class = pascal_slug(&view.name);
        writeln!(registry, "({tag:?}, {module}::open),").unwrap();
        let mut fields = String::new();
        let mut values = String::new();
        for field in &view.props {
            let ty = match field.ty {
                TypeRef::String { .. } => "String",
                TypeRef::Bool => "bool",
                TypeRef::Float { .. } => "f64",
                _ => return Err(format!("unsupported Linux view property {}", field.name)),
            };
            if field.optional {
                return Err(format!(
                    "optional Linux view property {} is unsupported",
                    field.name
                ));
            }
            let name = snake_ident(&field.name);
            writeln!(fields, "pub {name}: {ty},").unwrap();
            writeln!(values, r#"{name}: props.get({:?}).ok_or("missing {name}")?.parse().map_err(|_| "invalid {name}")?,"#,field.name).unwrap();
        }
        let mut methods = String::new();
        for event in &view.events {
            let (arg, payload) = match event.payload {
                TypeRef::Unit => ("", "None"),
                TypeRef::String { .. } => (", value: String", "Some(value.into())"),
                TypeRef::Bool => (", value: bool", "Some(value.into())"),
                TypeRef::Float { .. } => (", value: f64", "Some(value.into())"),
                _ => return Err(format!("unsupported Linux view event {}", event.name)),
            };
            writeln!(
                methods,
                "pub fn emit_{}(&self{arg}) {{ self.0.emit({:?}, {payload}) }}",
                snake_ident(&event.name),
                event.name
            )
            .unwrap();
        }
        writeln!(
            out,
            r#"pub mod {module} {{
    use exact_linux::desktop::views::{{self, gtk}};
    use super::super::implementation::{class};
    pub struct Props {{
        {fields}
    }}
    #[derive(Clone)]
    pub struct Events(views::Events);
    impl Events {{
        {methods}
    }}
    pub trait Implementation {{
        fn new(events: Events) -> Self;
        fn widget(&self) -> gtk::Widget;
        fn update(&mut self, props: Props);
    }}
    impl views::View for {class} {{
        fn child(&self) -> gtk::Widget {{ self.widget() }}
        fn apply(&mut self, props: &views::Props) -> Result<(), String> {{
            self.update(Props {{ {values} }});
            Ok(())
        }}
    }}
    pub(super) fn open(events: views::Events) -> Box<dyn views::View> {{
        Box::new({class}::new(Events(events)))
    }}
}}"#
        )
        .unwrap();
    }
    writeln!(
        out,
        "pub const VIEWS: &[(&str,exact_linux::desktop::views::Factory)] = &[{registry}];"
    )
    .unwrap();
    Ok(())
}
