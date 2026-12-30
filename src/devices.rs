use super::*;
use crate::lang::t;
use cpal::traits::{DeviceTrait, HostTrait};
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Choice {
    input: String,
    output: String,
    pub camera: u32,
}
static CURRENT: std::sync::RwLock<Choice> = std::sync::RwLock::new(Choice {
    input: String::new(),
    output: String::new(),
    camera: 0,
});
pub fn apply(c: &Choice) {
    if let Ok(mut g) = CURRENT.write() {
        g.clone_from(c);
    }
}
pub fn camera() -> u32 {
    CURRENT.read().map(|g| g.camera).unwrap_or_default()
}
pub fn device(input: bool) -> Option<cpal::Device> {
    let g = CURRENT.read().ok()?;
    let name = if input { &g.input } else { &g.output };
    let host = cpal::default_host();
    if name.is_empty() {
        return if input {
            host.default_input_device()
        } else {
            host.default_output_device()
        };
    }
    let mut devices = if input {
        host.input_devices().ok()?
    } else {
        host.output_devices().ok()?
    };
    devices.find(|d| d.name().as_ref().ok() == Some(name))
}
#[derive(Clone, Default)]
struct List {
    inputs: Vec<String>,
    outputs: Vec<String>,
    cameras: Vec<(u32, String)>,
}
fn enumerate() -> List {
    let host = cpal::default_host();
    let inputs = host
        .input_devices()
        .into_iter()
        .flatten()
        .filter_map(|d| d.name().ok())
        .collect();
    let outputs = host
        .output_devices()
        .into_iter()
        .flatten()
        .filter_map(|d| d.name().ok())
        .collect();
    let cameras = nokhwa::query(nokhwa::utils::ApiBackend::MediaFoundation)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| Some((i.index().as_index().ok()?, i.human_name())))
        .collect();
    List {
        inputs,
        outputs,
        cameras,
    }
}
pub fn panel(ui: &mut Ui, c: &mut Choice, save: &mut bool) {
    let ctx = ui.ctx().clone();
    let key = Id::new("audio-list");
    let busy = key.with("loading");
    let list = ctx.data(|d| d.get_temp::<List>(key));
    let waiting = ctx.data(|d| d.get_temp::<bool>(busy).unwrap_or_default());
    let reload = ui
        .horizontal(|ui| {
            ui.strong(t("Devices", "Устройства"));
            art::icon(
                ui,
                "refresh",
                t("Refresh devices", "Обновить устройства"),
                false,
            )
        })
        .inner;
    if !waiting && (reload || list.is_none()) {
        ctx.data_mut(|d| d.insert_temp(busy, true));
        std::thread::spawn(move || {
            let v = enumerate();
            ctx.data_mut(|d| {
                d.insert_temp(key, v);
                d.insert_temp(busy, false);
            });
            ctx.request_repaint();
        });
    }
    let Some(list) = list else {
        ui.spinner();
        return;
    };
    let default = t("Windows default", "По умолчанию Windows");
    let mut changed = false;
    for (label, selected, names) in [
        (t("Microphone", "Микрофон"), &mut c.input, list.inputs),
        (t("Speakers", "Динамики"), &mut c.output, list.outputs),
    ] {
        ui.label(label);
        ComboBox::from_id_salt(label)
            .width(ui.available_width())
            .selected_text(if selected.is_empty() {
                default
            } else {
                selected.as_str()
            })
            .truncate()
            .show_ui(ui, |ui| {
                changed |= ui
                    .selectable_value(selected, String::new(), default)
                    .changed();
                for name in &names {
                    changed |= ui.selectable_value(selected, name.clone(), name).changed();
                }
            });
        if !selected.is_empty() && !names.contains(selected) {
            ui.colored_label(
                Color32::LIGHT_RED,
                t("Device unavailable", "Устройство недоступно"),
            );
        }
    }
    ui.label(t("Camera", "Камера"));
    ComboBox::from_id_salt("camera")
        .width(ui.available_width())
        .selected_text(list.cameras.iter().find(|(i, _)| *i == c.camera).map_or(
            t("Camera unavailable", "Камера недоступна"),
            |(_, s)| s.as_str(),
        ))
        .truncate()
        .show_ui(ui, |ui| {
            for (id, name) in list.cameras {
                changed |= ui.selectable_value(&mut c.camera, id, name).changed();
            }
        });
    if changed {
        apply(c);
        *save = true;
    }
    ui.weak(t("Changes apply to the next call or playback. Direct calls may reveal your IP address.","Изменения вступят в силу при следующем звонке или воспроизведении. При прямой связи собеседник может узнать ваш IP-адрес."));
}
