/* Сгенерировано tools/fx-studio/build_presets.py из effects/*.json. */
window.FX_PRESETS = [
  {
    "version": 1,
    "id": "card_vortex",
    "name": "Вихрь карт",
    "duration_ms": 2200,
    "layers": [
      {
        "type": "vortex",
        "delay_ms": 0,
        "seed": 0,
        "count": 20,
        "radius_start": 120,
        "radius_end": 920,
        "turns": 1.35,
        "wobble_px": 24,
        "size_min": 44,
        "size_max": 64,
        "spin_cycles": 0.9,
        "clockwise": true,
        "alpha": 0.92,
        "fade": 0.22
      }
    ]
  },
  {
    "version": 1,
    "id": "cards",
    "name": "Карты",
    "duration_ms": 2200,
    "layers": [
      {
        "type": "cards",
        "delay_ms": 0,
        "seed": 0,
        "count": 16,
        "speed_min": 0.75,
        "speed_max": 1.4,
        "size": 64,
        "alpha": 0.95,
        "fade": 0.55,
        "safe_radius": 300,
        "sway_px": 18,
        "sway_cycles": 1.2,
        "tilt_deg": 7
      }
    ]
  },
  {
    "version": 1,
    "id": "coin_fountain",
    "name": "Фонтан монет",
    "duration_ms": 2200,
    "layers": [
      {
        "type": "fountain",
        "delay_ms": 0,
        "seed": 0,
        "count": 34,
        "start_radius": 90,
        "angle_min": 195,
        "angle_max": 345,
        "speed_min": 620,
        "speed_max": 1150,
        "gravity": 1400,
        "size_min": 30,
        "size_max": 54,
        "spin_speed": 5.0,
        "glow": 0.55,
        "alpha": 1.0,
        "spawn_ms": 220,
        "life_ms": 1200
      }
    ]
  },
  {
    "version": 1,
    "id": "coins",
    "name": "Монеты",
    "duration_ms": 2200,
    "layers": [
      {
        "type": "coins",
        "delay_ms": 0,
        "seed": 0,
        "count": 20,
        "speed_min": 0.7,
        "speed_max": 1.4,
        "size_min": 20,
        "size_max": 32,
        "alpha": 1.0,
        "fade": 0.5,
        "safe_radius": 300,
        "spin_cycles": 1.6,
        "sway_px": 14,
        "sway_cycles": 1.1,
        "tilt_deg": 8
      }
    ]
  },
  {
    "version": 1,
    "id": "confetti",
    "name": "Конфетти",
    "duration_ms": 2200,
    "layers": [
      {
        "type": "confetti",
        "delay_ms": 0,
        "seed": 0,
        "count": 60,
        "colors": [
          "#f2c954",
          "#e85d4a",
          "#5bc8f5",
          "#63d68b",
          "#b98cff",
          "#fff3d6"
        ],
        "size_min": 10,
        "size_max": 22,
        "speed_min": 0.55,
        "speed_max": 1.05,
        "sway_px": 52,
        "sway_cycles": 1.8,
        "spin_cycles": 2.4,
        "alpha": 0.95,
        "fade": 0.45,
        "ratio": 0.6,
        "safe_radius": 250
      }
    ]
  },
  {
    "version": 1,
    "id": "fireworks",
    "name": "Фейерверк",
    "duration_ms": 2200,
    "layers": [
      {
        "type": "fireworks",
        "delay_ms": 0,
        "seed": 0,
        "bursts": 4,
        "particles": 24,
        "burst_delay_ms": 300,
        "colors": [
          "#ffd166",
          "#ff5d5d",
          "#5bc8f5",
          "#63d68b",
          "#c792ff"
        ],
        "x_min": 0.18,
        "x_max": 0.82,
        "y_min": 0.14,
        "y_max": 0.46,
        "speed_min": 260,
        "speed_max": 700,
        "inner_ratio": 0.55,
        "gravity": 320,
        "size_min": 4,
        "size_max": 9,
        "trail_length": 42,
        "flash_size": 200,
        "alpha": 1.0,
        "life_ms": 1300
      }
    ]
  },
  {
    "version": 1,
    "id": "flash",
    "name": "Вспышка",
    "duration_ms": 1400,
    "layers": [
      {
        "type": "flash",
        "delay_ms": 0,
        "seed": 0,
        "color": "#fff2cc",
        "alpha": 0.28,
        "fade_p": 0.4
      }
    ]
  },
  {
    "version": 1,
    "id": "lightning",
    "name": "Молния",
    "duration_ms": 2200,
    "layers": [
      {
        "type": "lightning",
        "delay_ms": 0,
        "seed": 0,
        "bolts": 2,
        "waves": 2,
        "interval_ms": 500,
        "spawn_ms": 250,
        "life_ms": 280,
        "x_min": 0.12,
        "x_max": 0.88,
        "y_top": 0.02,
        "y_bottom": 0.66,
        "segments": 12,
        "jitter": 90,
        "branches": 2,
        "thickness": 5,
        "color": "#bfe6ff",
        "alpha": 1.0
      }
    ]
  },
  {
    "version": 1,
    "id": "loot_rain",
    "name": "Дождь добычи",
    "duration_ms": 2200,
    "layers": [
      {
        "type": "loot",
        "delay_ms": 0,
        "seed": 0,
        "count": 26,
        "speed_min": 0.5,
        "speed_max": 0.95,
        "size_min": 42,
        "size_max": 68,
        "sway_px": 24,
        "sway_cycles": 1.1,
        "tilt_deg": 14,
        "alpha": 0.95,
        "fade": 0.5,
        "safe_radius": 260
      }
    ]
  },
  {
    "version": 1,
    "id": "meteors",
    "name": "Метеоры",
    "duration_ms": 2200,
    "layers": [
      {
        "type": "meteors",
        "delay_ms": 0,
        "seed": 0,
        "count": 10,
        "side_spawn": false,
        "diagonal": true,
        "angle_deg": 32,
        "speed_min": 1100,
        "speed_max": 1800,
        "length": 240,
        "thickness": 8,
        "color": "#ffd9a0",
        "alpha": 1.0,
        "spawn_ms": 500,
        "life_ms": 1600
      }
    ]
  },
  {
    "version": 1,
    "id": "rings",
    "name": "Кольца",
    "duration_ms": 2200,
    "layers": [
      {
        "type": "rings",
        "delay_ms": 0,
        "seed": 0,
        "count": 3,
        "start_radius": 90,
        "end_radius": 700,
        "width": 2.5,
        "color": "#f2c954",
        "alpha": 0.5,
        "glow": 0.4,
        "stagger": 0.08
      }
    ]
  },
  {
    "version": 1,
    "id": "sparks",
    "name": "Искры",
    "duration_ms": 2200,
    "layers": [
      {
        "type": "sparks",
        "delay_ms": 0,
        "seed": 0,
        "count": 56,
        "origin_x": 0.5,
        "origin_y": 0.5,
        "start_radius": 140,
        "angle_min": 0,
        "angle_max": 360,
        "speed_min": 480,
        "speed_max": 1080,
        "gravity": 560,
        "size_min": 4,
        "size_max": 9,
        "trail_length": 72,
        "color": "#ffcf66",
        "alpha": 1.0,
        "life_ms": 950,
        "spawn_ms": 140
      }
    ]
  },
  {
    "version": 1,
    "id": "stars",
    "name": "Звёзды",
    "duration_ms": 2200,
    "layers": [
      {
        "type": "stars",
        "delay_ms": 0,
        "seed": 0,
        "count": 32,
        "colors": [
          "#fff6dc",
          "#ffe08a",
          "#ffd166",
          "#bfe6ff",
          "#d9c4ff"
        ],
        "size_min": 12,
        "size_max": 28,
        "spawn_ms": 900,
        "life_ms": 850,
        "x_min": 0.05,
        "x_max": 0.95,
        "y_min": 0.08,
        "y_max": 0.86,
        "center_radius": 230,
        "five_point_ratio": 0.35,
        "alpha": 1.0
      }
    ]
  }
];
