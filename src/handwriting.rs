//! Handwriting search: a drawing pad and an offline PP-OCRv6 recognizer.
//!
//! The recognizer is loaded lazily on first use.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::rc::Rc;

use anyhow::{Context, Result};
use gtk::prelude::*;
use image::{Rgb, RgbImage};
use pure_onnx_ocr::preprocessing::{RecPreProcessor, RecPreProcessorConfig};
use pure_onnx_ocr::recognition::RecInferenceSession;
use pure_onnx_ocr::RecDictionary;
use serde::Deserialize;

use crate::strokes::{distance, Point};

const CANVAS_SIZE: i32 = 320;
const MODEL_RESOURCE: &str = "/io/github/horooka/hanzi/handwriting/ppocrv6_tiny.onnx";
const YAML_RESOURCE: &str = "/io/github/horooka/hanzi/handwriting/ppocrv6_tiny.yml";

type ChangeCallback = Rc<dyn Fn(Vec<Vec<Point>>)>;

pub struct HandwritingPad {
    root: gtk::Box,
    area: gtk::DrawingArea,
    strokes: RefCell<Vec<Vec<Point>>>,
    current: RefCell<Option<Vec<Point>>>,
    on_change: RefCell<Option<ChangeCallback>>,
}

impl HandwritingPad {
    pub fn new() -> Rc<Self> {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
        root.add_css_class("handwriting-pad");
        root.set_halign(gtk::Align::Center);

        let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
        holder.add_css_class("stroke-card");
        holder.set_halign(gtk::Align::Center);

        let area = gtk::DrawingArea::new();
        area.add_css_class("handwriting-canvas");
        area.set_content_width(CANVAS_SIZE);
        area.set_content_height(CANVAS_SIZE);
        area.set_cursor_from_name(Some("crosshair"));
        holder.append(&area);

        let clear = gtk::Button::with_label("Clear");
        clear.add_css_class("flat");
        let undo = gtk::Button::with_label("Undo");
        undo.add_css_class("flat");
        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        controls.set_halign(gtk::Align::Center);
        controls.append(&clear);
        controls.append(&undo);

        root.append(&holder);
        root.append(&controls);

        let pad = Rc::new(Self {
            root,
            area,
            strokes: RefCell::new(Vec::new()),
            current: RefCell::new(None),
            on_change: RefCell::new(None),
        });

        {
            let weak = Rc::downgrade(&pad);
            pad.area.set_draw_func(move |_, cr, width, height| {
                if let Some(pad) = weak.upgrade() {
                    pad.draw(cr, width, height);
                }
            });
        }
        {
            let weak = Rc::downgrade(&pad);
            adw::StyleManager::default().connect_dark_notify(move |_| {
                if let Some(pad) = weak.upgrade() {
                    pad.area.queue_draw();
                }
            });
        }
        {
            let weak = Rc::downgrade(&pad);
            let drag = gtk::GestureDrag::new();
            drag.set_button(0);
            drag.connect_drag_begin(move |_, x, y| {
                if let Some(pad) = weak.upgrade() {
                    pad.drag_begin(x, y);
                }
            });
            let weak = Rc::downgrade(&pad);
            drag.connect_drag_update(move |gesture, offset_x, offset_y| {
                let Some((start_x, start_y)) = gesture.start_point() else {
                    return;
                };
                if let Some(pad) = weak.upgrade() {
                    pad.drag_update(start_x + offset_x, start_y + offset_y);
                }
            });
            let weak = Rc::downgrade(&pad);
            drag.connect_drag_end(move |_, _, _| {
                if let Some(pad) = weak.upgrade() {
                    pad.drag_end();
                }
            });
            pad.area.add_controller(drag);
        }
        {
            let weak = Rc::downgrade(&pad);
            clear.connect_clicked(move |_| {
                if let Some(pad) = weak.upgrade() {
                    pad.clear();
                }
            });
        }
        {
            let weak = Rc::downgrade(&pad);
            undo.connect_clicked(move |_| {
                if let Some(pad) = weak.upgrade() {
                    pad.undo();
                }
            });
        }

        pad
    }

    pub fn root(&self) -> &gtk::Box {
        &self.root
    }

    pub fn set_on_change(&self, callback: ChangeCallback) {
        *self.on_change.borrow_mut() = Some(callback);
    }

    pub fn clear(&self) {
        self.strokes.borrow_mut().clear();
        *self.current.borrow_mut() = None;
        self.area.queue_draw();
        self.notify();
    }

    pub fn undo(&self) {
        self.strokes.borrow_mut().pop();
        self.area.queue_draw();
        self.notify();
    }

    fn notify(&self) {
        let strokes = self.strokes.borrow().clone();
        if let Some(callback) = self.on_change.borrow().clone() {
            callback(strokes);
        }
    }

    fn drag_begin(&self, x: f64, y: f64) {
        *self.current.borrow_mut() = Some(vec![Point { x, y }]);
        self.area.queue_draw();
    }

    fn drag_update(&self, x: f64, y: f64) {
        let mut current = self.current.borrow_mut();
        let Some(stroke) = current.as_mut() else {
            return;
        };
        let point = Point { x, y };
        if stroke
            .last()
            .is_none_or(|last| distance(*last, point) > 1.5)
        {
            stroke.push(point);
            drop(current);
            self.area.queue_draw();
        }
    }

    fn drag_end(&self) {
        if let Some(stroke) = self.current.borrow_mut().take() {
            if !stroke.is_empty() {
                self.strokes.borrow_mut().push(stroke);
            }
        }
        self.area.queue_draw();
        self.notify();
    }

    fn draw(&self, cr: &gtk::cairo::Context, width: i32, height: i32) {
        let ink = self.area.style_context().color();
        let scale = width.min(height).max(1) as f64 / CANVAS_SIZE as f64;
        let _ = cr.save();
        cr.set_source_rgba(
            ink.red() as f64,
            ink.green() as f64,
            ink.blue() as f64,
            ink.alpha() as f64,
        );
        cr.set_line_width(4.0 * scale);
        cr.set_line_cap(gtk::cairo::LineCap::Round);
        cr.set_line_join(gtk::cairo::LineJoin::Round);

        let strokes = self.strokes.borrow();
        for stroke in strokes.iter() {
            draw_stroke(cr, stroke, scale);
        }
        if let Some(stroke) = self.current.borrow().as_ref() {
            draw_stroke(cr, stroke, scale);
        }
        let _ = cr.restore();
    }
}

fn draw_stroke(cr: &gtk::cairo::Context, stroke: &[Point], scale: f64) {
    if stroke.is_empty() {
        return;
    }
    cr.move_to(stroke[0].x, stroke[0].y);
    for point in &stroke[1..] {
        cr.line_to(point.x, point.y);
    }
    if stroke.len() == 1 {
        cr.arc(
            stroke[0].x,
            stroke[0].y,
            2.0 * scale,
            0.0,
            std::f64::consts::TAU,
        );
        let _ = cr.fill();
    } else {
        let _ = cr.stroke();
    }
}

#[derive(Debug, Clone)]
pub struct HandwritingCandidate {
    pub character: char,
}

pub struct HandwritingRecognizer {
    session: RecInferenceSession,
    dictionary: RecDictionary,
    preprocessor: RecPreProcessor,
    deck: HashSet<char>,
}

impl HandwritingRecognizer {
    pub fn load() -> Result<Self> {
        let model = gio::resources_lookup_data(MODEL_RESOURCE, gio::ResourceLookupFlags::NONE)
            .context("handwriting model resource missing")?;
        let yaml = gio::resources_lookup_data(YAML_RESOURCE, gio::ResourceLookupFlags::NONE)
            .context("handwriting config resource missing")?;
        let yaml = std::str::from_utf8(yaml.as_ref()).context("handwriting config is not UTF-8")?;

        let session = RecInferenceSession::from_bytes_with_input_height(model.as_ref(), 48)
            .context("could not load handwriting model")?;
        let dictionary = RecDictionary::from_inference_yml_str(yaml)
            .context("could not read handwriting dictionary")?;
        let preprocessor = RecPreProcessor::new(RecPreProcessorConfig::default());

        Ok(Self {
            session,
            dictionary,
            preprocessor,
            deck: deck_characters(),
        })
    }

    pub fn recognize(&self, strokes: &[Vec<Point>]) -> Vec<HandwritingCandidate> {
        if strokes.iter().all(Vec::is_empty) {
            return Vec::new();
        }

        let image = render_strokes(strokes);
        let Ok(batch) = self.preprocessor.process_images(&[image]) else {
            return Vec::new();
        };
        let Ok(output) = self.session.run(&batch) else {
            return Vec::new();
        };

        let shape = output.logits.shape();
        if shape.len() != 3 {
            return Vec::new();
        }
        let time_steps = shape[1];
        let classes = shape[2];
        let valid = output
            .valid_timesteps
            .first()
            .copied()
            .unwrap_or(time_steps)
            .min(time_steps);
        let mut scores = vec![f32::MIN; classes];
        for time in 0..valid {
            for (class, score) in scores.iter_mut().enumerate() {
                let value = output.logits[[0, time, class]];
                if value > *score {
                    *score = value;
                }
            }
        }

        let mut indices: Vec<usize> = (1..classes).collect();
        indices.sort_by(|a, b| {
            scores[*b]
                .partial_cmp(&scores[*a])
                .unwrap_or(Ordering::Equal)
        });

        let mut candidates = Vec::new();
        let mut seen = HashSet::new();
        for index in indices {
            let Some(token) = self.dictionary.token(index) else {
                continue;
            };
            let mut chars = token.chars();
            let Some(character) = chars.next() else {
                continue;
            };
            if chars.next().is_some() || !self.deck.contains(&character) {
                continue;
            }
            if seen.insert(character) {
                candidates.push(HandwritingCandidate { character });
                if candidates.len() >= 8 {
                    break;
                }
            }
        }
        candidates
    }
}

fn deck_characters() -> HashSet<char> {
    #[derive(Deserialize)]
    struct Deck {
        entries: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct Entry {
        simplified: String,
    }

    let deck: Deck = serde_json::from_str(include_str!("../data/vocab.json"))
        .expect("embedded vocab.json is valid");
    deck.entries
        .iter()
        .flat_map(|entry| entry.simplified.chars())
        .collect()
}

fn render_strokes(strokes: &[Vec<Point>]) -> RgbImage {
    let mut image =
        RgbImage::from_pixel(CANVAS_SIZE as u32, CANVAS_SIZE as u32, Rgb([255, 255, 255]));
    let points: Vec<Point> = strokes.iter().flatten().copied().collect();
    if points.is_empty() {
        return image;
    }

    let min_x = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max_x = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let min_y = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let max_y = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    let span = (max_x - min_x).max(max_y - min_y).max(1.0);
    let scale = 260.0 / span;
    let center_x = (min_x + max_x) / 2.0;
    let center_y = (min_y + max_y) / 2.0;
    let map = |point: Point| Point {
        x: 160.0 + (point.x - center_x) * scale,
        y: 160.0 + (point.y - center_y) * scale,
    };

    for stroke in strokes {
        if stroke.len() == 1 {
            stamp(&mut image, map(stroke[0]), 4);
            continue;
        }
        for pair in stroke.windows(2) {
            let a = map(pair[0]);
            let b = map(pair[1]);
            draw_thick_line(&mut image, a, b, 4);
        }
    }
    image
}

fn draw_thick_line(image: &mut RgbImage, a: Point, b: Point, radius: i32) {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let steps = dx.abs().max(dy.abs()).max(1.0).ceil() as i32;
    for step in 0..=steps {
        let t = step as f64 / steps as f64;
        stamp(
            image,
            Point {
                x: a.x + dx * t,
                y: a.y + dy * t,
            },
            radius,
        );
    }
}

fn stamp(image: &mut RgbImage, point: Point, radius: i32) {
    let cx = point.x.round() as i32;
    let cy = point.y.round() as i32;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dy * dy > radius * radius {
                continue;
            }
            let x = cx + dx;
            let y = cy + dy;
            if x >= 0 && y >= 0 && x < image.width() as i32 && y < image.height() as i32 {
                image.put_pixel(x as u32, y as u32, Rgb([0, 0, 0]));
            }
        }
    }
}
