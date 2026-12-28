/* Сгенерировано tools/fx-studio/build_presets.py из effects/*.json. */
window.FX_PRESETS = [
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
        "count": 18,
        "speed_min": 0.75,
        "speed_max": 1.4,
        "size": 64,
        "alpha": 0.95,
        "fade": 0.55,
        "safe_radius": 300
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
        "count": 24,
        "speed_min": 0.7,
        "speed_max": 1.4,
        "size_min": 18,
        "size_max": 30,
        "alpha": 1.0,
        "fade": 0.5,
        "safe_radius": 300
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
        "count": 80,
        "colors": [
          "#f2c954",
          "#ff6b6b",
          "#66ccff",
          "#88e08a",
          "#ff9ff3",
          "#ffffff"
        ],
        "size_min": 7,
        "size_max": 16,
        "speed_min": 0.55,
        "speed_max": 1.1,
        "sway_px": 40,
        "sway_cycles": 2.0,
        "alpha": 0.95,
        "fade": 0.5,
        "ratio": 0.55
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
        "particles": 30,
        "burst_delay_ms": 300,
        "colors": [
          "#ffd866",
          "#ff6b6b",
          "#66ccff",
          "#88e08a"
        ],
        "x_min": 0.2,
        "x_max": 0.8,
        "y_min": 0.16,
        "y_max": 0.48,
        "speed_min": 220,
        "speed_max": 620,
        "gravity": 320,
        "size_min": 3,
        "size_max": 7,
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
        "color": "#ffffff",
        "alpha": 0.35,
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
        "life_ms": 240,
        "x_min": 0.15,
        "x_max": 0.85,
        "y_top": 0.03,
        "y_bottom": 0.72,
        "segments": 12,
        "jitter": 90,
        "thickness": 6,
        "color": "#d6ecff",
        "alpha": 0.95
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
        "count": 14,
        "angle_deg": 32,
        "speed_min": 950,
        "speed_max": 1500,
        "length": 180,
        "thickness": 6,
        "color": "#ffd88a",
        "alpha": 1.0,
        "spawn_ms": 700,
        "life_ms": 1500,
        "trail_dots": 6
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
        "width": 2,
        "color": "#f2c954",
        "alpha": 0.45,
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
        "count": 64,
        "origin_x": 0.5,
        "origin_y": 0.5,
        "angle_min": 0,
        "angle_max": 360,
        "speed_min": 300,
        "speed_max": 1000,
        "gravity": 800,
        "size_min": 3,
        "size_max": 8,
        "color": "#ffd866",
        "alpha": 1.0,
        "life_ms": 1000,
        "spawn_ms": 120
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
        "count": 42,
        "colors": [
          "#ffffff",
          "#ffe9a8",
          "#f2c954",
          "#cfe8ff"
        ],
        "size_min": 5,
        "size_max": 14,
        "spawn_ms": 900,
        "life_ms": 800,
        "x_min": 0.05,
        "x_max": 0.95,
        "y_min": 0.08,
        "y_max": 0.85,
        "alpha": 1.0
      }
    ]
  }
];
