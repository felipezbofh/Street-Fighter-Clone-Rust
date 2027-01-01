use macroquad::prelude::*;
use street_fighter_rust::assets::FIGHTER_SPRITES;
use street_fighter_rust::audio_macos::AudioOutput;
use street_fighter_rust::controller::{
    map_snapshot_with_kind, ControllerManager, ControllerProfile,
};
use street_fighter_rust::game::{
    FighterPad, GameInputs, GameMode, StreetFighterGame, SCREEN_HEIGHT, SCREEN_WIDTH, STAGES,
};
use street_fighter_rust::gpu::{create_present_material, GpuAccelerator};

fn window_conf() -> Conf {
    Conf {
        window_title: "Street Fighter — Native Rust Edition".to_owned(),
        window_width: 1200,
        window_height: 820,
        window_resizable: true,
        high_dpi: true,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    // Starts in Free Play by default (`true`) and CRT scanlines OFF (`scanlines = false`)
    let mut game = StreetFighterGame::new(true);
    let audio = AudioOutput::new();
    let mut controllers = ControllerManager::new();
    let mut gpu = GpuAccelerator::new();
    let gpu_material = if gpu.is_active() {
        create_present_material()
    } else {
        None
    };

    let mut screen_img = Image::gen_image_color(SCREEN_WIDTH as u16, SCREEN_HEIGHT as u16, BLACK);
    gpu.process_rgba_frame(&mut game.framebuffer, SCREEN_WIDTH, SCREEN_HEIGHT, false);
    screen_img.bytes.copy_from_slice(&game.framebuffer);
    let screen_tex = Texture2D::from_image(&screen_img);
    screen_tex.set_filter(FilterMode::Nearest);

    let mut paused = false;
    let mut muted = false;
    let mut scanlines = false; // CRT lines OFF by default
    let mut show_panel = false;
    let mut show_help = true;
    let mut accum = 0.0f32;
    let mut status_msg = String::new();
    let mut status_timer = 0.0f32;

    loop {
        let dt = get_frame_time().min(0.05);
        let (pad_inputs, pad_ui) = controllers.poll();

        if is_key_pressed(KeyCode::Tab) || pad_ui.toggle_panel {
            show_panel = !show_panel;
        }
        if is_key_pressed(KeyCode::V) || pad_ui.toggle_scanlines {
            scanlines = !scanlines;
            status_msg = format!(
                "CRT Scanlines: {}",
                if scanlines { "ON" } else { "OFF" }
            );
            status_timer = 2.0;
        }
        if is_key_pressed(KeyCode::F6) {
            gpu.toggle_enabled();
            status_msg = format!("GPU Offload: {}", gpu.status_label());
            status_timer = 2.4;
        }
        if is_key_pressed(KeyCode::M) {
            muted = !muted;
        }
        if is_key_pressed(KeyCode::P) {
            paused = !paused;
        }
        if is_key_pressed(KeyCode::F1) {
            show_help = !show_help;
        }
        if is_key_pressed(KeyCode::F5) || pad_ui.cycle_profile {
            controllers.selected_profile = controllers.selected_profile.next();
            status_msg = format!(
                "Controller Profile: {} (Active: {})",
                controllers.selected_profile.label(),
                controllers.active_profile_label()
            );
            status_timer = 2.5;
        }
        if is_key_pressed(KeyCode::F3) {
            game.free_play = !game.free_play;
            status_msg = if game.free_play {
                "Mode: FREE PLAY".to_string()
            } else {
                "Mode: 1 COIN 1 CREDIT".to_string()
            };
            status_timer = 2.0;
        }
        if is_key_pressed(KeyCode::Backspace) {
            game.reset();
            paused = false;
            status_msg = "Reset to Title Screen".to_string();
            status_timer = 1.8;
        }

        // Player 1 Keyboard (WASD or Arrows + U/I/O Punches + J/K/L Kicks, plus Space/Z/X/C convenience)
        let p1_kb = FighterPad {
            left: is_key_down(KeyCode::A) || is_key_down(KeyCode::Left),
            right: is_key_down(KeyCode::D) || is_key_down(KeyCode::Right),
            up: is_key_down(KeyCode::W) || is_key_down(KeyCode::Up),
            down: is_key_down(KeyCode::S) || is_key_down(KeyCode::Down),
            lp: is_key_down(KeyCode::U) || is_key_down(KeyCode::Z),
            mp: is_key_down(KeyCode::I) || is_key_down(KeyCode::X),
            hp: is_key_down(KeyCode::O) || is_key_down(KeyCode::Space),
            lk: is_key_down(KeyCode::J) || is_key_down(KeyCode::C),
            mk: is_key_down(KeyCode::K) || is_key_down(KeyCode::B),
            hk: is_key_down(KeyCode::L) || is_key_down(KeyCode::N),
        };

        // Player 2 Keyboard (Numpad 4/6/8/5 Move + Numpad 7/9/- Punches + Numpad 1/2/3 Kicks, or F/H/T/G)
        let p2_kb = FighterPad {
            left: is_key_down(KeyCode::Kp4) || is_key_down(KeyCode::F),
            right: is_key_down(KeyCode::Kp6) || is_key_down(KeyCode::H),
            up: is_key_down(KeyCode::Kp8) || is_key_down(KeyCode::T),
            down: is_key_down(KeyCode::Kp5) || is_key_down(KeyCode::G),
            lp: is_key_down(KeyCode::Kp7) || is_key_down(KeyCode::R),
            mp: is_key_down(KeyCode::Kp9) || is_key_down(KeyCode::Y),
            hp: is_key_down(KeyCode::KpSubtract) || is_key_down(KeyCode::RightShift),
            lk: is_key_down(KeyCode::Kp1),
            mk: is_key_down(KeyCode::Kp2),
            hk: is_key_down(KeyCode::Kp3),
        };

        let inputs = GameInputs {
            p1: merge_pad(p1_kb, pad_inputs.p1),
            p2: merge_pad(p2_kb, pad_inputs.p2),
            start1: is_key_down(KeyCode::Key1) || is_key_down(KeyCode::Enter) || pad_inputs.start1,
            start2: is_key_down(KeyCode::Key2) || pad_inputs.start2,
            coin1: is_key_down(KeyCode::Key5) || pad_inputs.coin1,
            coin2: is_key_down(KeyCode::Key6) || pad_inputs.coin2,
        };

        let mut stepped = false;
        if paused {
            if is_key_pressed(KeyCode::Period) {
                game.step_frame(inputs);
                stepped = true;
            }
        } else {
            accum += dt;
            let frame_step = 1.0f32 / 60.0f32;
            let mut steps = 0;
            while accum >= frame_step && steps < 3 {
                accum -= frame_step;
                game.step_frame(inputs);
                if !muted {
                    audio.push_samples(&game.audio_samples);
                }
                stepped = true;
                steps += 1;
            }
        }

        if stepped {
            gpu.process_rgba_frame(&mut game.framebuffer, SCREEN_WIDTH, SCREEN_HEIGHT, false);
            screen_img.bytes.copy_from_slice(&game.framebuffer);
            screen_tex.update(&screen_img);
        }

        if status_timer > 0.0 {
            status_timer = (status_timer - dt).max(0.0);
        }

        clear_background(Color::from_rgba(11, 13, 20, 255));

        let win_w = screen_width();
        let win_h = screen_height();
        let has_pad = !controllers.controllers.is_empty();
        let footer_h = if show_help {
            if has_pad { 52.0 } else { 32.0 }
        } else {
            0.0
        };
        let panel_w = if show_panel {
            (win_w * 0.40).clamp(380.0, 520.0)
        } else {
            0.0
        };
        let play_area_w = (win_w - panel_w).max(240.0);
        let play_area_h = (win_h - footer_h).max(200.0);

        let pad = 16.0;
        let avail_w = (play_area_w - pad * 2.0).max(100.0);
        let avail_h = (play_area_h - pad * 2.0).max(100.0);
        let scale = (avail_w / SCREEN_WIDTH as f32).min(avail_h / SCREEN_HEIGHT as f32);
        let draw_w = (SCREEN_WIDTH as f32 * scale).floor();
        let draw_h = (SCREEN_HEIGHT as f32 * scale).floor();
        let draw_x = ((play_area_w - draw_w) * 0.5).floor();
        let draw_y = ((play_area_h - draw_h) * 0.5).floor();

        draw_rectangle(
            draw_x - 6.0,
            draw_y - 6.0,
            draw_w + 12.0,
            draw_h + 12.0,
            Color::from_rgba(24, 28, 42, 255),
        );
        draw_rectangle_lines(
            draw_x - 6.0,
            draw_y - 6.0,
            draw_w + 12.0,
            draw_h + 12.0,
            2.0,
            Color::from_rgba(55, 75, 120, 255),
        );

        let using_gpu_shader = gpu.is_active() && gpu_material.is_some();
        if using_gpu_shader {
            if let Some(mat) = &gpu_material {
                mat.set_uniform("u_resolution", vec2(SCREEN_WIDTH as f32, SCREEN_HEIGHT as f32));
                mat.set_uniform("u_scanlines", if scanlines { 1.0f32 } else { 0.0f32 });
                gl_use_material(mat);
            }
        }
        draw_texture_ex(
            &screen_tex,
            draw_x,
            draw_y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(draw_w, draw_h)),
                ..Default::default()
            },
        );
        if using_gpu_shader {
            gl_use_default_material();
        }

        // CPU fallback scanlines only when GPU shader offload is unavailable/disabled
        if scanlines && !using_gpu_shader {
            let line_step = (draw_h / SCREEN_HEIGHT as f32).max(2.0);
            let mut y = draw_y;
            while y < draw_y + draw_h {
                draw_line(
                    draw_x,
                    y,
                    draw_x + draw_w,
                    y,
                    1.0,
                    Color::from_rgba(0, 0, 0, 52),
                );
                y += line_step;
            }
        }

        if paused {
            draw_rectangle(
                draw_x + 16.0,
                draw_y + 12.0,
                190.0,
                28.0,
                Color::from_rgba(0, 0, 0, 200),
            );
            draw_text(
                "PAUSED (. step)",
                draw_x + 24.0,
                draw_y + 31.0,
                18.0,
                YELLOW,
            );
        }

        if status_timer > 0.0 {
            draw_rectangle(
                draw_x + 10.0,
                draw_y + draw_h - 38.0,
                draw_w - 20.0,
                28.0,
                Color::from_rgba(15, 22, 38, 220),
            );
            draw_text(
                &status_msg,
                draw_x + 18.0,
                draw_y + draw_h - 19.0,
                16.0,
                SKYBLUE,
            );
        }

        if show_panel {
            draw_side_panel(
                play_area_w,
                0.0,
                panel_w,
                win_h - footer_h,
                &game,
                &mut controllers,
                muted,
                scanlines,
                &gpu.status_label(),
            );
        }

        if show_help {
            draw_rectangle(
                0.0,
                win_h - footer_h,
                win_w,
                footer_h,
                Color::from_rgba(17, 20, 30, 255),
            );
            draw_line(
                0.0,
                win_h - footer_h,
                win_w,
                win_h - footer_h,
                1.0,
                Color::from_rgba(45, 55, 80, 255),
            );
            let mode_str = if game.free_play { "FREE" } else { "1C/1C" };
            let legend = format!(
                "[5] Coin ({})  [1/Enter] 1P  [2] 2P VS  [WASD/Arrows] Move  [U/I/O] Punch  [J/K/L] Kick  |  [Tab] Panel  [F5] Pad: {}  [F6] GPU  [V] CRT  [M] Mute  [F3] {}",
                game.credits,
                controllers.active_profile_label(),
                mode_str
            );
            let top_y = if has_pad { win_h - 32.0 } else { win_h - 11.0 };
            draw_text(
                &legend,
                12.0,
                top_y,
                13.5,
                Color::from_rgba(195, 205, 225, 255),
            );
            if has_pad {
                let pad_name = &controllers.controllers[0].name;
                let pad_line = format!(
                    "Pad ({} - {}): {}",
                    pad_name,
                    controllers.active_profile_label(),
                    controllers.active_controls_summary()
                );
                draw_text(
                    &pad_line,
                    12.0,
                    win_h - 11.0,
                    13.5,
                    Color::from_rgba(120, 225, 175, 255),
                );
            }
        }

        next_frame().await;
    }
}

fn merge_pad(a: FighterPad, b: FighterPad) -> FighterPad {
    FighterPad {
        left: a.left || b.left,
        right: a.right || b.right,
        up: a.up || b.up,
        down: a.down || b.down,
        lp: a.lp || b.lp,
        mp: a.mp || b.mp,
        hp: a.hp || b.hp,
        lk: a.lk || b.lk,
        mk: a.mk || b.mk,
        hk: a.hk || b.hk,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_side_panel(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    game: &StreetFighterGame,
    controllers: &mut ControllerManager,
    muted: bool,
    scanlines: bool,
    gpu_status: &str,
) {
    draw_rectangle(x, y, w, h, Color::from_rgba(16, 19, 28, 255));
    draw_line(x, y, x, y + h, 1.5, Color::from_rgba(50, 62, 92, 255));

    let pad = 14.0;
    let mut cy = y + 26.0;
    draw_text(
        "STREET FIGHTER — STATUS & CONTROLLERS",
        x + pad,
        cy,
        17.0,
        SKYBLUE,
    );
    cy += 22.0;

    let mode_name = match game.mode {
        GameMode::Attract => "Title / Attract",
        GameMode::CountrySelect => "Country Select",
        GameMode::VsIntro => "VS Screen",
        GameMode::RoundIntro => "Round Intro",
        GameMode::Fighting => "Fighting",
        GameMode::RoundOver => "Round Over",
        GameMode::BonusStage => "Bonus Stage",
        GameMode::ContinuePrompt => "Continue",
        GameMode::VictoryEnding => "Ending",
        GameMode::GameOver => "Game Over",
        GameMode::NameEntry => "Name Entry",
    };
    let stg = &STAGES[game.current_stage_idx];
    let f0 = FIGHTER_SPRITES[game.fighters[0].char_id].name;
    let f1 = FIGHTER_SPRITES[game.fighters[1].char_id].name;
    draw_text(
        &format!(
            "State: {}  |  {} ({} vs {})",
            mode_name, stg.country_name, f0, f1
        ),
        x + pad,
        cy,
        13.5,
        LIGHTGRAY,
    );
    cy += 19.0;
    draw_text(
        &format!(
            "Audio: {}  |  CRT: {}  |  GPU: {}",
            if muted { "MUTED" } else { "ON" },
            if scanlines { "ON" } else { "OFF" },
            gpu_status,
        ),
        x + pad,
        cy,
        13.5,
        LIGHTGRAY,
    );
    cy += 26.0;

    draw_text(
        "Controller Profile ([F5] or R3 to cycle):",
        x + pad,
        cy,
        14.0,
        SKYBLUE,
    );
    cy += 10.0;
    let profiles = [
        ControllerProfile::Auto,
        ControllerProfile::Ps5,
        ControllerProfile::Xbox,
        ControllerProfile::Generic,
    ];
    let pw = (w - pad * 2.0 - 18.0) / 4.0;
    let mouse = mouse_position();
    let clicked = is_mouse_button_pressed(MouseButton::Left);

    for (i, prof) in profiles.iter().enumerate() {
        let px = x + pad + i as f32 * (pw + 6.0);
        let active = controllers.selected_profile == *prof;
        let hovered =
            mouse.0 >= px && mouse.0 <= px + pw && mouse.1 >= cy && mouse.1 <= cy + 26.0;
        if clicked && hovered {
            controllers.selected_profile = *prof;
        }
        let bg = if active {
            Color::from_rgba(48, 120, 90, 255)
        } else if hovered {
            Color::from_rgba(36, 44, 68, 255)
        } else {
            Color::from_rgba(24, 29, 44, 255)
        };
        draw_rectangle(px, cy, pw, 26.0, bg);
        draw_text(prof.label(), px + 6.0, cy + 17.0, 12.0, WHITE);
    }
    cy += 38.0;

    if controllers.controllers.is_empty() {
        draw_rectangle(
            x + pad,
            cy,
            w - pad * 2.0,
            54.0,
            Color::from_rgba(24, 28, 42, 255),
        );
        draw_text(
            "No game controller detected.",
            x + pad + 10.0,
            cy + 21.0,
            14.5,
            YELLOW,
        );
        draw_text(
            "Connect USB or Bluetooth PS5 DualSense / Xbox controller.",
            x + pad + 10.0,
            cy + 40.0,
            12.5,
            LIGHTGRAY,
        );
        cy += 68.0;
    } else {
        for (idx, c) in controllers.controllers.iter().enumerate() {
            let eff = c.effective_kind(controllers.selected_profile);
            let mapped = map_snapshot_with_kind(&c.state, eff);
            draw_rectangle(
                x + pad,
                cy,
                w - pad * 2.0,
                74.0,
                Color::from_rgba(24, 29, 44, 255),
            );
            draw_text(
                &format!("P{}: {} [{} -> {}]", idx + 1, c.name, c.backend, eff.label()),
                x + pad + 8.0,
                cy + 18.0,
                13.5,
                Color::from_rgba(120, 225, 175, 255),
            );
            draw_text(
                &format!(
                    "Dir L:{} R:{} U:{} D:{} | P:{}{}{} K:{}{}{}",
                    mapped.left as u8,
                    mapped.right as u8,
                    mapped.up as u8,
                    mapped.down as u8,
                    mapped.lp as u8,
                    mapped.mp as u8,
                    mapped.hp as u8,
                    mapped.lk as u8,
                    mapped.mk as u8,
                    mapped.hk as u8,
                ),
                x + pad + 8.0,
                cy + 39.0,
                12.5,
                LIGHTGRAY,
            );
            draw_text(
                &format!(
                    "Stick ({:+.2},{:+.2}) Coin:{} 1P:{} 2P:{}",
                    c.state.stick_x,
                    c.state.stick_y,
                    mapped.coin as u8,
                    mapped.start1 as u8,
                    mapped.start2 as u8
                ),
                x + pad + 8.0,
                cy + 58.0,
                12.5,
                Color::from_rgba(180, 200, 225, 255),
            );
            cy += 82.0;
        }
    }

    cy += 6.0;
    draw_text("6-Button Controller Reference:", x + pad, cy, 14.0, SKYBLUE);
    cy += 18.0;
    let specs = [
        (
            "PS5 DualSense (USB / BT)",
            "Punches: Square (LP), Triangle (MP), R1 (HP) | Kicks: Cross (LK), Circle (MK), R2 (HK)",
        ),
        (
            "  PS5 System",
            "8-Way: D-Pad / Left Stick | Coin: Create | 1P: Options | 2P: Touchpad | Panel: L1",
        ),
        (
            "Xbox Series / One (USB / BT)",
            "Punches: X (LP), Y (MP), RB (HP) | Kicks: A (LK), B (MK), RT (HK)",
        ),
        (
            "  Xbox System",
            "8-Way: D-Pad / Left Stick | Coin: View | 1P: Menu | 2P: Share | Panel: LB",
        ),
        (
            "Special Moves (Ryu & Ken)",
            "Hadouken: D, DF, F + Punch | Shoryuken: F, D, DF + Punch | Tatsumaki: D, DB, B + Kick",
        ),
    ];
    for (title, desc) in specs {
        draw_text(
            title,
            x + pad,
            cy,
            12.8,
            Color::from_rgba(240, 210, 120, 255),
        );
        cy += 15.0;
        draw_text(
            desc,
            x + pad + 6.0,
            cy,
            11.5,
            Color::from_rgba(190, 200, 220, 255),
        );
        cy += 19.0;
    }
}
