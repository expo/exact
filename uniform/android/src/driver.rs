//! The devices that this renderer leaves to the host (LLP 1172.023.007 D16). It draws with Vulkan into
//! Android's buffers, and there the drivers of these have crashed, shown a black page or drawn a wrong
//! one for other apps. The host's own drawing works on all of them.

/// By `ro.product.board`: Samsung's chips before the Exynos 9825, and one of Rockchip that is very slow.
const BOARDS: [&str; 15] = [
    "exynos7870",
    "exynos7872",
    "exynos7880",
    "exynos7884",
    "exynos7885",
    "exynos7904",
    "exynos8890",
    "exynos8895",
    "exynos9609",
    "exynos9610",
    "exynos9611",
    "exynos9810",
    "exynos9820",
    "exynos9825",
    "rk30sdk",
];
/// The first Android whose MediaTek drivers are not known for it, as the version of the vendor's part.
const MEDIATEK: u32 = 32;
const VULKAN_1_3: u32 = 1 << 22 | 3 << 12;

/// What a driver says of itself, in [Vulkan's own numbers](https://registry.khronos.org/vulkan/specs/latest/man/html/VkPhysicalDeviceProperties.html).
pub struct Driver<'a> {
    pub vendor: u32,
    pub device: u32,
    pub api: u32,
    pub version: u32,
    pub name: &'a str,
}

/// Why not to open the driver here, from the system's properties.
pub fn refused_device(property: impl Fn(&str) -> String) -> Option<String> {
    let board = property("ro.product.board");
    if BOARDS.contains(&board.as_str()) {
        return Some(format!("the driver of the board {board} is not used"));
    }
    if property("ro.com.google.clientidbase") == "android-huawei" {
        return Some("Huawei's drivers are not used".into());
    }
    let version = |name| property(name).parse::<u32>().ok();
    let vendor = version("ro.vendor.build.version.sdk").or_else(|| version("ro.build.version.sdk"));
    let hardware = property("ro.hardware");
    let mediatek = hardware.strip_prefix("mt");
    let mediatek = mediatek.is_some_and(|rest| rest.starts_with(|it: char| it.is_ascii_digit()));
    (mediatek && vendor.unwrap_or(0) < MEDIATEK)
        .then(|| format!("MediaTek's drivers before Android {MEDIATEK} are not used"))
}

/// Why not to draw with this driver.
pub fn refused_driver(it: &Driver) -> Option<String> {
    let known = match it.vendor {
        // Huawei.
        0x19E5 => true,
        // Samsung: the first Xclipse, whose driver says the same version for all of them.
        0x144D => it.api < VULKAN_1_3,
        // Imagination: all before the C series, and the Pixel 10's before its driver 25.1.
        0x1010 => {
            let old = [
                "SGX", "Rogue", "GE8", "GM9", "AXE", "AXM", "AXT", "BXE", "BXM", "BXS", "BXT",
            ];
            old.iter().any(|series| it.name.contains(series))
                || it.device == 0x7106_1212 && it.version < 6_794_074
        }
        _ => false,
    };
    known.then(|| format!("the driver of {} is not used", it.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(own: &[(&str, &str)]) -> Option<String> {
        refused_device(|name| {
            let found = own.iter().find(|(it, _)| *it == name);
            found.map_or_else(String::new, |(_, value)| value.to_string())
        })
    }

    #[test]
    fn a_device_is_left_to_the_host_by_what_its_system_says() {
        let google = ("ro.com.google.clientidbase", "android-google");
        let pixel = [
            ("ro.product.board", "redfin"),
            google,
            ("ro.vendor.build.version.sdk", "34"),
        ];
        assert_eq!(device(&pixel), None);
        assert_eq!(device(&[]), None);
        assert!(device(&[("ro.product.board", "exynos9820")]).is_some());
        assert!(device(&[("ro.com.google.clientidbase", "android-huawei")]).is_some());
        let mediatek = |sdk| {
            device(&[
                ("ro.hardware", "mt6765"),
                ("ro.vendor.build.version.sdk", sdk),
                ("ro.build.version.sdk", "34"),
            ])
        };
        assert!(mediatek("30").is_some());
        assert_eq!(mediatek("33"), None);
        // Without a version of the vendor's part, the system's is the vendor's too.
        assert_eq!(mediatek(""), None);
    }

    #[test]
    fn a_driver_is_left_to_the_host_by_what_it_says_of_itself() {
        let driver = |vendor, device, api, version, name| {
            refused_driver(&Driver {
                vendor,
                device,
                api,
                version,
                name,
            })
        };
        // What the two phones that the renderer is measured on say.
        assert_eq!(
            driver(
                0x5143,
                0x0602_0000,
                4_198_528,
                2_149_490_688,
                "Adreno (TM) 620"
            ),
            None
        );
        let ten = "PowerVR D-Series DXT-48-1536 MC1";
        assert_eq!(driver(0x1010, 0x7106_1212, 4_210_991, 6_794_074, ten), None);
        assert!(driver(0x1010, 0x7106_1212, 4_210_991, 6_794_073, ten).is_some());
        assert!(driver(0x1010, 1, VULKAN_1_3, 1, "PowerVR Rogue GE8320").is_some());
        assert!(driver(0x1010, 1, VULKAN_1_3, 1, "PowerVR B-Series BXM-8-256").is_some());
        assert!(driver(0x144D, 1, 4_198_400, 1, "Samsung Xclipse 920").is_some());
        assert_eq!(
            driver(0x144D, 1, VULKAN_1_3, 1, "Samsung Xclipse 940"),
            None
        );
        assert!(driver(0x19E5, 1, VULKAN_1_3, 1, "Maleoon 910").is_some());
    }
}
