use serde_json::Value;
use std::path::PathBuf;

/// This machine as MyGS describes it (protocol 3 device facts); the adapter never probes it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Device {
    pub vram_mib: Option<u64>,
    pub screen: Option<(u32, u32)>,
    /// An NVIDIA GPU that is not known to lack DLSS.
    pub rtx: bool,
    /// For example `AuthenticAMD`; empty when unknown.
    pub cpu_vendor: String,
    /// A CPU without AVX2, BMI2 and FMA: the renderer is built for x86-64-v3 and would crash.
    pub cpu_too_old: bool,
}

impl Device {
    /// From the `device` object MyGS sends with `hello`, `launch.plan` and `job.plan`. Missing
    /// or malformed fields read as unknown, which gives the safe defaults.
    pub fn from_facts(facts: &Value) -> Device {
        let text = |key: &str| facts[key].as_str().unwrap_or_default().to_owned();
        let screen = facts["screen"].as_array().and_then(|size| match &size[..] {
            [w, h] => Some((
                u32::try_from(w.as_u64()?).ok()?,
                u32::try_from(h.as_u64()?).ok()?,
            )),
            _ => None,
        });
        // DLSS runs on RTX cards only. MyGS sends no name, or "nvidia graphics", when it cannot read
        // the model, and the driver says "NVIDIA Graphics Device" for a card it does not know.
        let name = text("gpu_name").to_ascii_lowercase();
        let rtx = facts["gpu_vendor"] == "nvidia"
            && (name.is_empty() || name.contains("rtx") || name.starts_with("nvidia graphics"));
        Device {
            vram_mib: facts["vram_mib"].as_u64(),
            screen,
            rtx,
            cpu_vendor: text("cpu_vendor"),
            cpu_too_old: facts["cpu_level"] == "x86_64",
        }
    }
}

/// DLSS needs an NVIDIA RTX GPU and NVIDIA's own files, which the player downloads.
#[derive(Debug, PartialEq)]
pub enum Dlss {
    NoRtx,
    NotInstalled,
    /// The folder of the files.
    Installed(PathBuf),
}

#[derive(Debug, PartialEq)]
pub struct Defaults {
    pub lighting: &'static str,
    pub dlss: Dlss,
}

/// `dlss_dir`: the folder of NVIDIA's files when they are there (`dlss_files::installed`).
pub fn defaults(d: &Device, dlss_dir: Option<PathBuf>) -> Defaults {
    let vram = d.vram_mib.unwrap_or(0);
    Defaults {
        lighting: if vram >= 16 * 1024 {
            "original"
        } else {
            "fast"
        },
        dlss: match dlss_dir {
            _ if !d.rtx => Dlss::NoRtx,
            Some(dir) => Dlss::Installed(dir),
            None => Dlss::NotInstalled,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn nvidia_facts() {
        let d = Device::from_facts(&json!({
            "gpu_vendor": "nvidia", "gpu_name": "NVIDIA GeForce RTX 4080", "vram_mib": 16376,
            "cpu_vendor": "GenuineIntel", "cpu_level": "x86_64_v3", "os": "Linux",
            "screen": [3840, 2160]
        }));
        assert_eq!(
            d,
            Device {
                vram_mib: Some(16376),
                screen: Some((3840, 2160)),
                rtx: true,
                cpu_vendor: "GenuineIntel".into(),
                cpu_too_old: false,
            }
        );
        assert_eq!(
            defaults(&d, None),
            Defaults {
                lighting: "fast",
                dlss: Dlss::NotInstalled,
            }
        );
        assert_eq!(
            defaults(&d, Some("/data/dlss/1".into())).dlss,
            Dlss::Installed("/data/dlss/1".into())
        );
    }

    #[test]
    fn dlss_is_for_rtx_cards() {
        for (name, rtx) in [
            ("NVIDIA GeForce RTX 2060", true),
            ("NVIDIA RTX A4000", true),
            ("NVIDIA TITAN RTX", true),
            ("NVIDIA Graphics Device", true),
            ("nvidia graphics", true),
            ("", true),
            ("NVIDIA GeForce GTX 1660", false),
            ("Quadro P2000", false),
            ("nouveau graphics", false),
        ] {
            let d = Device::from_facts(&json!({"gpu_vendor": "nvidia", "gpu_name": name}));
            assert_eq!(d.rtx, rtx, "{name}");
        }
    }

    #[test]
    fn amd_facts_with_large_vram() {
        let d = Device::from_facts(&json!({
            "gpu_vendor": "amd", "gpu_name": "", "vram_mib": 16384, "cpu_vendor": "AuthenticAMD",
            "cpu_level": "x86_64_v3", "os": "Linux", "screen": null
        }));
        assert_eq!((d.screen, d.rtx), (None, false));
        assert_eq!(
            defaults(&d, Some("/data/dlss/1".into())),
            Defaults {
                lighting: "original",
                dlss: Dlss::NoRtx,
            }
        );
    }

    #[test]
    fn missing_or_malformed_facts_are_safe() {
        let safe = Defaults {
            lighting: "fast",
            dlss: Dlss::NoRtx,
        };
        for facts in [
            json!(null),
            json!({}),
            json!({"gpu_vendor": 3, "vram_mib": "lots", "screen": [1, -2]}),
            json!({"screen": [99999999999u64, 1]}),
        ] {
            let d = Device::from_facts(&facts);
            assert_eq!(defaults(&d, None), safe, "{facts}");
            assert_eq!(d.screen, None, "{facts}");
        }
    }
}
