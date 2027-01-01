use street_fighter_rust::assets::{
    char_to_tx_tile, sprite_palettes, stage_palettes, title_palettes, tx_palettes, GfxAssets,
    BG_TILE_COUNT, FG_TILE_COUNT, FIGHTER_SPRITES, SPR_TILE_COUNT, TX_TILE_COUNT,
};
use street_fighter_rust::audio::{SfAudio, SoundEvent, SAMPLES_PER_FRAME};
use street_fighter_rust::controller::{
    detect_controller_kind, map_snapshot_with_kind, ControllerInfo, ControllerManager,
    ControllerProfile, DetectedKind, GamepadSnapshot,
};
use street_fighter_rust::game::{
    ActionKind, FighterPad, GameInputs, GameMode, StreetFighterGame, MAX_HP, SCREEN_HEIGHT,
    SCREEN_WIDTH, STAGES,
};

#[test]
fn assets_decoded_cleanly_without_external_roms() {
    let gfx = GfxAssets::new();
    assert_eq!(gfx.bg_tiles.len(), BG_TILE_COUNT * 256);
    assert_eq!(gfx.fg_tiles.len(), FG_TILE_COUNT * 256);
    assert_eq!(gfx.spr_tiles.len(), SPR_TILE_COUNT * 256);
    assert_eq!(gfx.tx_tiles.len(), TX_TILE_COUNT * 64);
    assert_eq!(gfx.tilerom.len(), 0x40000);

    // Verify pixel values stay strictly within 4bpp (0..=15) and 2bpp (0..=3).
    assert!(gfx.bg_tiles.iter().all(|&p| p <= 15));
    assert!(gfx.fg_tiles.iter().all(|&p| p <= 15));
    assert!(gfx.spr_tiles.iter().all(|&p| p <= 15));
    assert!(gfx.tx_tiles.iter().all(|&p| p <= 3));

    // All 12 fighters have non-empty artwork in gfx3 and valid sprite palettes.
    assert_eq!(FIGHTER_SPRITES.len(), 12);
    let spr_pals = sprite_palettes();
    for fighter in &FIGHTER_SPRITES {
        assert!(usize::from(fighter.palette) < spr_pals.len());
        let idle0 = fighter.idle[0];
        let mut visible_pixels = 0usize;
        for r in 0..usize::from(idle0.rows) {
            for c in 0..usize::from(idle0.cols) {
                let code = usize::from(idle0.base_tile) + r * 16 + c;
                let slice = &gfx.spr_tiles[code * 256..(code + 1) * 256];
                visible_pixels += slice.iter().filter(|&&px| px != 15).count();
            }
        }
        assert!(
            visible_pixels > 200,
            "Fighter {} idle pose had too few visible pixels ({})",
            fighter.name,
            visible_pixels
        );
    }

    let (_tbg, _tfg) = title_palettes();
    for c in 0..5 {
        let (_sbg, _sfg) = stage_palettes(c);
    }
    assert_eq!(tx_palettes().len(), 16);
    assert_ne!(char_to_tx_tile('S'), char_to_tx_tile('F'));
}

#[test]
fn starts_in_free_play_and_title_screen_replaces_copyright_with_game_name() {
    let game = StreetFighterGame::new(true);
    assert!(game.free_play, "Game must start in Free Play by default");
    assert_eq!(game.mode, GameMode::Attract);
    assert_eq!(
        game.framebuffer.len(),
        SCREEN_WIDTH * SCREEN_HEIGHT * 4
    );

    // Decode visible TX tilemap text rows into ASCII to verify title screen branding:
    // - Must contain "STREET FIGHTER" and "FREE PLAY"
    // - Must NOT contain "CAPCOM", "1987", or copyright symbol tile `0x24`!
    let mut all_text = String::new();
    for row in 2..30 {
        for col in 8..56 {
            let code = game.tx_vram[row * 64 + col] & 0x3ff;
            assert_ne!(
                code, 0x24,
                "Copyright symbol tile (0x24) must not appear on the title screen"
            );
            let ch = match code {
                0..=9 => (b'0' + (code as u8)) as char,
                10..=35 => (b'A' + ((code - 10) as u8)) as char,
                0x3c => ' ',
                _ => '_',
            };
            all_text.push(ch);
        }
        all_text.push('\n');
    }

    assert!(
        all_text.contains("STREET FIGHTER"),
        "Title screen bottom text must show the name of the game ('STREET FIGHTER'), got:\n{all_text}"
    );
    assert!(
        all_text.contains("FREE PLAY"),
        "Title screen must display 'FREE PLAY'"
    );
    assert!(
        !all_text.contains("CAPCOM"),
        "Company name must be removed from title screen"
    );
    assert!(
        !all_text.contains("1987"),
        "Year must be removed from title screen"
    );

    // Also verify the FG brick-wall pixels rendered non-black graphics onto the RGBA framebuffer
    let non_black_px = game
        .framebuffer
        .chunks_exact(4)
        .filter(|px| px[0] > 10 || px[1] > 10 || px[2] > 10)
        .count();
    assert!(non_black_px > 40_000);
}

#[test]
fn free_play_starts_campaign_selects_country_and_renders_all_ten_stages() {
    let mut game = StreetFighterGame::new(true);
    assert_eq!(game.credits, 0);

    // Press 1P Start with 0 coins in Free Play -> enters CountrySelect immediately!
    game.step_frame(GameInputs {
        start1: true,
        ..Default::default()
    });
    assert_eq!(game.mode, GameMode::CountrySelect);

    // Release Start, then press LP to confirm Japan -> enters VsIntro vs Retsu!
    game.step_frame(GameInputs::default());
    game.step_frame(GameInputs {
        p1: FighterPad {
            lp: true,
            ..Default::default()
        },
        ..Default::default()
    });
    assert_eq!(game.mode, GameMode::VsIntro);
    assert_eq!(game.fighters[0].char_id, 0); // Ryu
    assert_eq!(game.fighters[1].char_id, 2); // Retsu

    // Verify all 10 stages render rich, distinct, non-empty RGBA frames
    for stage_idx in 0..STAGES.len() {
        game.current_stage_idx = stage_idx;
        game.fighters[1].char_id = STAGES[stage_idx].opponent_char_id;
        game.mode = GameMode::Fighting;
        game.render();
        let lit = game
            .framebuffer
            .chunks_exact(4)
            .filter(|px| px[0] > 16 || px[1] > 16 || px[2] > 16)
            .count();
        assert!(
            lit > 50_000,
            "Stage {} ({}) rendered too few lit pixels: {}",
            stage_idx,
            STAGES[stage_idx].country_name,
            lit
        );
    }
}

#[test]
fn combat_and_hadouken_special_motion_work_accurately() {
    let mut game = StreetFighterGame::new(true);
    game.start_versus_match();
    game.begin_round();
    game.mode = GameMode::Fighting;
    game.fighters[0].x = 240.0;
    game.fighters[1].x = 290.0; // Within punch reach (50 px)

    // 1. Test normal Heavy Punch melee damage
    game.step_frame(GameInputs {
        p1: FighterPad {
            hp: true,
            ..Default::default()
        },
        ..Default::default()
    });
    for _ in 0..16 {
        game.step_frame(GameInputs::default());
    }
    assert!(
        game.fighters[1].hp < MAX_HP,
        "Opponent HP should decrease after Heavy Punch connects"
    );

    // 2. Test Hadouken motion: Down -> Down-Forward -> Forward + Punch!
    game.fighters[0].x = 180.0;
    game.fighters[1].x = 380.0;
    game.fighters[0].action = ActionKind::Idle;
    game.fighters[0].action_timer = 0;

    // Down
    game.step_frame(GameInputs {
        p1: FighterPad {
            down: true,
            ..Default::default()
        },
        ..Default::default()
    });
    // Down-Forward
    game.step_frame(GameInputs {
        p1: FighterPad {
            down: true,
            right: true,
            ..Default::default()
        },
        ..Default::default()
    });
    // Forward + LP
    game.step_frame(GameInputs {
        p1: FighterPad {
            right: true,
            lp: true,
            ..Default::default()
        },
        ..Default::default()
    });
    assert_eq!(game.fighters[0].action, ActionKind::Hadouken);

    // Step through windup until fireball projectile spawns
    for _ in 0..15 {
        game.step_frame(GameInputs::default());
    }
    assert!(
        !game.projectiles.is_empty(),
        "Hadouken projectile must spawn after windup"
    );
}

#[test]
fn audio_adpcm_voices_and_ym2151_bgm_synthesize_real_waveforms() {
    let mut audio = SfAudio::new();
    assert_eq!(audio.clip_count(), 68);
    // Verify Hadouken / Round / Impact ADPCM clips decoded cleanly
    assert!(audio.clip_samples(1).len() > 1000);
    assert!(audio.clip_samples(0x10).len() > 2000);
    assert!(audio.clip_samples(0x1f).len() > 4000);

    let mut buf = [0.0f32; SAMPLES_PER_FRAME];

    // Trigger Stage 1 (Retsu) YM2151 FM BGM + Hadouken ADPCM voice simultaneously
    audio.trigger(SoundEvent::StageBgm(0));
    audio.trigger(SoundEvent::VoiceHadouken);

    let mut peak = 0.0f32;
    for _ in 0..12 {
        audio.render_frame(&mut buf);
        for &s in &buf {
            assert!(s.is_finite() && (-1.0..=1.0).contains(&s));
            peak = peak.max(s.abs());
        }
    }
    assert!(
        peak > 0.05,
        "Mixed YM2151 FM + MSM5205 ADPCM output should have audible signal, got peak={peak}"
    );
}

#[test]
fn usb_xbox_and_ps5_controllers_map_all_six_buttons_and_directions() {
    // Verify USB vendor ID auto-detection for Sony PS5 DualSense (0x054C) and Microsoft Xbox (0x045E)
    assert_eq!(
        detect_controller_kind("USB Gamepad", "", Some(0x054C)),
        DetectedKind::Ps5
    );
    assert_eq!(
        detect_controller_kind("DualSense Wireless Controller", "", None),
        DetectedKind::Ps5
    );
    assert_eq!(
        detect_controller_kind("USB Controller", "", Some(0x045E)),
        DetectedKind::Xbox
    );
    assert_eq!(
        detect_controller_kind("Xbox Series X Controller", "", None),
        DetectedKind::Xbox
    );

    // Verify 6-button mapping for PS5 & Xbox
    let snap = GamepadSnapshot {
        dpad_down: true,
        stick_x: 0.8,
        west: true,  // Square / X -> LP
        north: true, // Triangle / Y -> MP
        r1: true,    // R1 / RB -> HP
        south: true, // Cross / A -> LK
        east: true,  // Circle / B -> MK
        r2: true,    // R2 / RT -> HK
        start: true,
        select: true,
        ..Default::default()
    };

    for kind in [DetectedKind::Ps5, DetectedKind::Xbox] {
        let m = map_snapshot_with_kind(&snap, kind);
        assert!(m.down && m.right && !m.left && !m.up);
        assert!(m.lp && m.mp && m.hp);
        assert!(m.lk && m.mk && m.hk);
        assert!(m.start1 && m.coin);
    }

    // Verify 2-controller P1 + P2 evaluation in ControllerManager
    let mut mgr = ControllerManager::new();
    mgr.selected_profile = ControllerProfile::Auto;
    mgr.controllers = vec![
        ControllerInfo {
            name: "PS5 DualSense".to_string(),
            category: String::new(),
            backend: "USB-HID",
            vendor_id: Some(0x054C),
            detected_kind: DetectedKind::Ps5,
            state: GamepadSnapshot {
                west: true,
                dpad_right: true,
                ..Default::default()
            },
        },
        ControllerInfo {
            name: "Xbox Controller".to_string(),
            category: String::new(),
            backend: "USB-HID",
            vendor_id: Some(0x045E),
            detected_kind: DetectedKind::Xbox,
            state: GamepadSnapshot {
                r2: true,
                dpad_left: true,
                ..Default::default()
            },
        },
    ];
    let (inputs, _ui) = mgr.evaluate_controllers();
    assert!(inputs.p1.lp && inputs.p1.right);
    assert!(inputs.p2.hk && inputs.p2.left);
}

#[test]
fn attract_mode_animates_brick_wall_and_live_demo_fight() {
    let mut game = StreetFighterGame::new(true);
    assert_eq!(game.mode, GameMode::Attract);
    assert_eq!(game.attract_phase, 0);

    // Phase 0: Brick wall punch-through must animate between intact wall and broken wall
    let fb_intact = game.framebuffer.clone();
    for _ in 0..80 {
        game.step_frame(GameInputs::default());
    }
    assert_ne!(
        fb_intact, game.framebuffer,
        "Brick wall intro should animate across frames"
    );

    // Step through full 4-phase attract cycle and verify every phase + live demo movement
    let mut seen = [false; 4];
    let mut demo_moved = false;
    let mut demo_start_x = None;
    for _ in 0..1200 {
        seen[usize::from(game.attract_phase)] = true;
        if game.attract_phase == 3 && game.mode_timer == 40 {
            demo_start_x = Some((game.fighters[0].x, game.fighters[1].x));
        }
        if game.attract_phase == 3 && game.mode_timer == 140 {
            if let Some((x0, x1)) = demo_start_x {
                if (game.fighters[0].x - x0).abs() > 2.0 || (game.fighters[1].x - x1).abs() > 2.0 {
                    demo_moved = true;
                }
            }
        }
        game.step_frame(GameInputs::default());
        assert_eq!(game.mode, GameMode::Attract);
    }
    assert!(
        seen.iter().all(|&s| s),
        "All 4 attract phases should be visited: {:?}",
        seen
    );
    assert!(demo_moved, "Live demo fighters should actively move and fight");
    assert!(game.attract_cycle >= 1, "Attract loop should advance cycles");

    // Pressing 1P Start during attract immediately enters Country Select in Free Play
    let mut start = GameInputs::default();
    start.start1 = true;
    game.step_frame(start);
    assert_eq!(game.mode, GameMode::CountrySelect);
}

#[test]
fn jump_poses_use_clean_non_overlapping_sprite_rects() {
    use street_fighter_rust::assets::FIGHTER_SPRITES;

    // Ryu & Ken straight jump must be 2x6 (no right-edge sliver) and somersault 3x3 centered
    for id in [0usize, 1] {
        let sp = &FIGHTER_SPRITES[id];
        assert_eq!((sp.jump_up.cols, sp.jump_up.rows), (2, 6));
        for tuck in sp.jump_tuck {
            assert_eq!((tuck.cols, tuck.rows), (3, 3));
            assert_eq!(tuck.oy, -24);
        }
    }

    // Verify in-game straight jump vs diagonal jump poses
    let mut game = StreetFighterGame::new(true);
    game.start_versus_match();
    for _ in 0..250 {
        game.step_frame(GameInputs::default());
        if game.mode == GameMode::Fighting {
            break;
        }
    }
    assert_eq!(game.mode, GameMode::Fighting);

    // Diagonal forward jump -> enters somersault near apex with clean 3x3 rect
    let mut fwd_jump = GameInputs::default();
    fwd_jump.p1.up = true;
    fwd_jump.p1.right = true;
    game.step_frame(fwd_jump);
    let mut saw_somersault = false;
    for _ in 0..35 {
        game.step_frame(GameInputs::default());
        let p = game.fighters[0].current_pose();
        if p.cols == 3 && p.rows == 3 && p.oy == -24 {
            saw_somersault = true;
        }
    }
    assert!(saw_somersault, "Diagonal jump should display clean 3x3 somersault pose");
}
