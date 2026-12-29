use super::{ProjectAction, button_font};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_project::OpenError;
use app_window::FileDrop;
use eframe::egui::{self, Sense, Shape, Ui, pos2, vec2};

pub(super) fn input(ui: &Ui, transfer: Option<FileDrop>) -> (bool, Option<ProjectAction>) {
    if let Some(transfer) = transfer {
        let action = match transfer {
            FileDrop::Path(path) => ProjectAction::Open(vec![path]),
            FileDrop::InvalidSelection => ProjectAction::RejectSelection(OpenError::ChooseOneFolder),
            FileDrop::TransferFailed => ProjectAction::RejectSelection(OpenError::Unavailable),
        };
        return (false, Some(action));
    }
    // Two paths suffice to reject any multi-item drop. Only the project worker inspects disk.
    ui.input(|i| {
        let files = &i.raw.dropped_files;
        let dropped = (!files.is_empty())
            .then(|| ProjectAction::Open(files.iter().take(2).map(|file| file.path().to_owned()).collect()));
        (!i.raw.hovered_files.is_empty(), dropped)
    })
}

pub(super) fn show(ui: &mut Ui, language: Language) {
    let accent = Accent::of(ui.ctx());
    let ink = Palette::of(ui.ctx()).foreground;
    let label = language.text(Text::DropFolderToOpen);
    let width = ui.available_width().max(1.);
    let font = button_font(ui);
    let mut job = egui::text::LayoutJob::simple(label.into(), font, ink, (width - 18.).max(1.));
    job.halign = egui::Align::Center;
    let text = ui.painter().layout_job(job);
    let height = (width * 0.38).min(ui.available_height()).max(text.size().y + 94.);
    let (bounds, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label));
    let rect = bounds.shrink(2.);
    if rect.width() < 60. || !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, 10., accent.gamma_multiply(0.08));
    let mut border = Vec::new();
    egui::epaint::tessellator::path::rounded_rectangle(&mut border, egui::epaint::RoundedRect::new(rect, 10.));
    border.push(border[0]);
    painter.extend(Shape::dashed_line(&border, (1.8, accent), 8., 6.));
    let center = rect.center() - vec2(0., text.size().y * 0.5 + 6.);
    let mut y = rect.top() + 12.;
    while y < rect.bottom() - 6. {
        let mut x = rect.left() + 12.;
        while x < rect.right() - 6. {
            painter.circle_filled(pos2(x, y), 0.9, accent.gamma_multiply(0.43));
            x += 16.;
        }
        y += 16.;
    }
    let at = |x, y| center + vec2(x, y);
    let outline = [
        (-24., -19.),
        (-7., -19.),
        (-3., -13.),
        (24., -13.),
        (27., -10.),
        (27., 18.),
        (24., 21.),
        (-24., 21.),
        (-27., 18.),
        (-27., -16.),
    ];
    painter.add(Shape::closed_line(
        outline.map(|(x, y)| at(x, y)).to_vec(),
        (3., accent),
    ));
    painter.line_segment([at(0., -4.), at(0., 11.)], (2.5, ink));
    painter.add(Shape::line(vec![at(-7., 4.), at(0., 11.), at(7., 4.)], (2.5, ink)));
    painter.galley(at(0., 34.), text, ink);
}
