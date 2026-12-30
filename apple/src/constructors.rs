use super::*;

// Both measurers use the same registry ownership, seek check and initial navigation.
// Only the plain callback is nullable at the C boundary.
macro_rules! session_constructors {
    ($trait:ident, $core_engine:ident,
     $boot:ident, $boot_inputs:ident, $boot_core:ident, $boot_selected:ident,
     $create:ident, $callback:ty, |$measure:ident| $platform:expr) => {
        impl Session {
            #[cfg(not(exact_core_product))]
            pub fn $boot<const OPEN: bool>(
                bytes: &[u8],
                id: u64,
                width: f32,
                height: f32,
                font: f32,
                measure: Box<dyn $trait>,
            ) -> Result<Self, String> {
                Self::$boot_inputs::<OPEN, true>(bytes, id, width, height, font, measure)
            }
            #[cfg(not(exact_core_product))]
            pub fn $boot_inputs<const OPEN: bool, const INPUTS: bool>(
                bytes: &[u8],
                id: u64,
                width: f32,
                height: f32,
                font: f32,
                measure: Box<dyn $trait>,
            ) -> Result<Self, String> {
                #[cfg(exact_apple_canvas)]
                {
                    let _ = (bytes, id, width, height, font, measure);
                    Err("create this product with its selected canvas constructor".into())
                }
                #[cfg(not(exact_apple_canvas))]
                Self::$boot_core(bytes, id, host_viewport(width, height, font), measure, OPEN)
            }

            /// Use the product’s engine and host style column. The host can defer opening the root.
            #[cfg(not(exact_apple_canvas))]
            #[doc(hidden)]
            pub fn $boot_core(
                bytes: &[u8],
                id: u64,
                viewport: Viewport,
                measure: Box<dyn $trait>,
                open: bool,
            ) -> Result<Self, String> {
                let engine = core_product::engine(bytes, id, measure, viewport, false)?;
                Self::prepare(engine, open)
            }

            #[cfg(not(exact_core_product))]
            pub(crate) fn $boot_selected<const INPUTS: bool>(
                bytes: &[u8],
                id: u64,
                viewport: Viewport,
                measure: Box<dyn $trait>,
                links: crate::links::Registry,
            ) -> Result<Self, String> {
                #[cfg(exact_apple_canvas)]
                {
                    let _ = (bytes, id, viewport, measure, links);
                    Err("create this product with its selected canvas constructor".into())
                }
                #[cfg(not(exact_apple_canvas))]
                {
                    #[allow(unused_mut)]
                    let mut engine =
                        core_product::engine(bytes, id, measure, viewport, !links.list_seek)?;
                    #[cfg(not(target_os = "android"))]
                    links.configure::<true>(&mut engine);
                    Self::prepare(engine, links.open_at_creation)
                }
            }
        }

        /// # Safety
        /// The plan is readable for len bytes. The callback borrows its inputs and stays live until free.
        /// Transfer the selection from exact_links_create exactly once.
        pub unsafe fn $create<const INPUTS: bool>(
            (bytes, len): (*const u8, usize),
            id: u64,
            width: f32,
            height: f32,
            font: f32,
            $measure: $callback,
            links: *mut c_void,
        ) -> *mut c_void {
            // Core products compile links into the engine. A null handle asks us to open
            // the root here. Any other value leaves the first open to the host.
            #[cfg(exact_core_product)]
            let open = links.is_null();
            #[cfg(not(exact_core_product))]
            let links = links::Registry::take(links);
            let result = if bytes.is_null() || len == 0 {
                Err("empty plan; embed a compiled plan".into())
            } else if let Some(platform) = $platform {
                let plan = slice::from_raw_parts(bytes, len);
                let viewport = host_viewport(width, height, font);
                #[cfg(exact_core_product)]
                {
                    Session::$boot_core(plan, id, viewport, Box::new(platform), open)
                }
                #[cfg(not(exact_core_product))]
                Session::$boot_selected::<INPUTS>(plan, id, viewport, Box::new(platform), links)
            } else {
                Err("missing text measurer; supply the platform callback".into())
            };
            Box::into_raw(Box::new(result.unwrap_or_else(Session::failed))).cast()
        }

        #[cfg(not(exact_core_no_std))]
        #[doc(hidden)]
        pub fn $core_engine(
            bytes: &[u8],
            id: u64,
            measure: Box<dyn $trait>,
            viewport: Viewport,
        ) -> Result<CoreEngine, String> {
            core_product::engine(bytes, id, measure, viewport, false)
        }
    };
}

session_constructors!(
    Platform,
    core_engine,
    boot,
    boot_inputs,
    boot_core,
    boot_selected,
    create,
    Option<Measure>,
    |measure| measure.map(PlatformMeasure)
);

#[cfg(not(exact_core_no_std))]
session_constructors!(
    StyledPlatform,
    core_styled_engine,
    boot_styled,
    boot_styled_inputs,
    boot_core_styled,
    boot_styled_selected,
    create_styled,
    StyledMeasure,
    |measure| Some(PlatformStyledMeasure(measure))
);
