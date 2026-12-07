#include <furi.h>
#include <gui/gui.h>
#include <input/input.h>
#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>

extern uint32_t vux_flipper_render_splash(uint32_t tick, uint8_t* out_buf, size_t out_len);
extern uint32_t vux_flipper_render_menu(uint8_t selected, uint8_t* out_buf, size_t out_len);
extern uint32_t vux_flipper_render_frame(
    uint8_t scene,
    int32_t rot_step,
    uint8_t wireframe,
    uint8_t show_hud,
    uint8_t* out_buf,
    size_t out_len);
extern void vux_flipper_maze_move(int32_t* px_q16, int32_t* py_q16, int32_t angle_step, int32_t dir);
extern uint32_t vux_flipper_render_maze(
    int32_t px_q16,
    int32_t py_q16,
    int32_t angle_step,
    uint8_t show_map,
    uint8_t* out_buf,
    size_t out_len);

typedef enum {
    VuxModeSplash = 0,
    VuxModeMenu = 1,
    VuxModeMaze = 2,
    VuxModeView = 3,
} VuxAppMode;

typedef struct {
    VuxAppMode mode;
    uint32_t splash_tick;
    uint8_t menu_idx;
    uint8_t scene;
    int32_t rot_step;
    uint8_t wireframe;
    uint8_t show_hud;
    bool auto_spin;
    int32_t maze_x;
    int32_t maze_y;
    int32_t maze_ang;
    uint8_t maze_map;
    uint8_t vram[1024];
    FuriMutex* mutex;
} VuxAppState;

static void vux_render_current(VuxAppState* st) {
    if(st->mode == VuxModeSplash) {
        vux_flipper_render_splash(st->splash_tick, st->vram, sizeof(st->vram));
    } else if(st->mode == VuxModeMenu) {
        vux_flipper_render_menu(st->menu_idx, st->vram, sizeof(st->vram));
    } else if(st->mode == VuxModeMaze) {
        vux_flipper_render_maze(
            st->maze_x,
            st->maze_y,
            st->maze_ang,
            st->maze_map,
            st->vram,
            sizeof(st->vram));
    } else {
        vux_flipper_render_frame(
            st->scene,
            st->rot_step,
            st->wireframe,
            st->show_hud,
            st->vram,
            sizeof(st->vram));
    }
}

static void vux_draw_callback(Canvas* canvas, void* ctx) {
    VuxAppState* st = (VuxAppState*)ctx;
    furi_mutex_acquire(st->mutex, FuriWaitForever);

    canvas_clear(canvas);
    canvas_set_color(canvas, ColorBlack);

    for(int y = 0; y < 64; y++) {
        int row = y * 16;
        for(int bx = 0; bx < 16; bx++) {
            uint8_t byte = st->vram[row + bx];
            if(byte == 0) continue;
            int x0 = bx * 8;
            for(int bit = 0; bit < 8; bit++) {
                if(byte & (0x80u >> bit)) {
                    canvas_draw_dot(canvas, x0 + bit, y);
                }
            }
        }
    }

    furi_mutex_release(st->mutex);
}

static void vux_input_callback(InputEvent* input_event, void* ctx) {
    FuriMessageQueue* queue = (FuriMessageQueue*)ctx;
    // Non-blocking put (timeout 0) prevents Flipper GUI thread deadlock during shutdown or burst input
    furi_message_queue_put(queue, input_event, 0);
}

int32_t vectorux_showcase_app(void* p) {
    UNUSED(p);

    VuxAppState* st = malloc(sizeof(VuxAppState));
    if(!st) {
        return -1;
    }
    st->mode = VuxModeSplash;
    st->splash_tick = 0;
    st->menu_idx = 0;
    st->scene = 0;
    st->rot_step = 0;
    st->wireframe = 0;
    st->show_hud = 1;
    st->auto_spin = true;
    // Start player in open corridor (1.5, 1.5) facing East (angle 0)
    st->maze_x = 98304;
    st->maze_y = 98304;
    st->maze_ang = 0;
    st->maze_map = 1;
    st->mutex = furi_mutex_alloc(FuriMutexTypeNormal);
    if(!st->mutex) {
        free(st);
        return -1;
    }

    vux_render_current(st);

    FuriMessageQueue* event_queue = furi_message_queue_alloc(8, sizeof(InputEvent));
    ViewPort* view_port = view_port_alloc();
    if(!event_queue || !view_port) {
        if(view_port) view_port_free(view_port);
        if(event_queue) furi_message_queue_free(event_queue);
        furi_mutex_free(st->mutex);
        free(st);
        return -1;
    }
    view_port_draw_callback_set(view_port, vux_draw_callback, st);
    view_port_input_callback_set(view_port, vux_input_callback, event_queue);

    Gui* gui = furi_record_open(RECORD_GUI);
    gui_add_view_port(gui, view_port, GuiLayerFullscreen);

    InputEvent event;
    bool running = true;
    while(running) {
        uint32_t timeout = (st->mode == VuxModeMenu || st->mode == VuxModeMaze) ? 150 : 60;
        FuriStatus status = furi_message_queue_get(event_queue, &event, timeout);
        furi_mutex_acquire(st->mutex, FuriWaitForever);

        if(st->mode == VuxModeSplash) {
            if(status == FuriStatusOk && event.type == InputTypeShort) {
                if(event.key == InputKeyBack) {
                    running = false;
                } else {
                    st->mode = VuxModeMenu;
                }
            } else {
                st->splash_tick += 1;
                if(st->splash_tick >= 38) {
                    st->mode = VuxModeMenu;
                }
            }
        } else if(st->mode == VuxModeMenu) {
            if(status == FuriStatusOk &&
               (event.type == InputTypeShort || event.type == InputTypeRepeat)) {
                if(event.key == InputKeyBack) {
                    running = false;
                } else if(event.key == InputKeyUp) {
                    st->menu_idx = (uint8_t)((st->menu_idx + 6) % 7);
                } else if(event.key == InputKeyDown) {
                    st->menu_idx = (uint8_t)((st->menu_idx + 1) % 7);
                } else if(event.key == InputKeyOk) {
                    if(st->menu_idx == 0) {
                        st->mode = VuxModeMaze;
                    } else {
                        st->scene = (uint8_t)(st->menu_idx - 1);
                        st->mode = VuxModeView;
                    }
                }
            }
        } else if(st->mode == VuxModeMaze) {
            if(status == FuriStatusOk) {
                if(event.key == InputKeyBack) {
                    if(event.type == InputTypeLong) {
                        running = false;
                    } else if(event.type == InputTypeShort) {
                        st->menu_idx = 0;
                        st->mode = VuxModeMenu;
                    }
                } else if(event.key == InputKeyOk && event.type == InputTypeShort) {
                    st->maze_map = (uint8_t)!st->maze_map;
                } else if(event.type == InputTypeShort || event.type == InputTypeRepeat) {
                    if(event.key == InputKeyUp) {
                        vux_flipper_maze_move(&st->maze_x, &st->maze_y, st->maze_ang, 1);
                    } else if(event.key == InputKeyDown) {
                        vux_flipper_maze_move(&st->maze_x, &st->maze_y, st->maze_ang, -1);
                    } else if(event.key == InputKeyLeft) {
                        st->maze_ang = (st->maze_ang + 31) & 31;
                    } else if(event.key == InputKeyRight) {
                        st->maze_ang = (st->maze_ang + 1) & 31;
                    }
                }
            }
        } else {
            // VuxModeView
            if(status == FuriStatusOk) {
                if(event.key == InputKeyBack) {
                    if(event.type == InputTypeLong) {
                        running = false;
                    } else if(event.type == InputTypeShort) {
                        st->menu_idx = (uint8_t)(st->scene + 1);
                        st->mode = VuxModeMenu;
                    }
                } else if(event.key == InputKeyOk) {
                    if(event.type == InputTypeLong) {
                        st->auto_spin = !st->auto_spin;
                    } else if(event.type == InputTypeShort) {
                        st->wireframe = (uint8_t)!st->wireframe;
                    }
                } else if(event.type == InputTypeShort || event.type == InputTypeRepeat) {
                    if(event.key == InputKeyUp) {
                        st->scene = (uint8_t)((st->scene + 5) % 6);
                    } else if(event.key == InputKeyDown) {
                        st->scene = (uint8_t)((st->scene + 1) % 6);
                    } else if(event.key == InputKeyLeft) {
                        st->auto_spin = false;
                        st->rot_step -= 1;
                    } else if(event.key == InputKeyRight) {
                        st->auto_spin = false;
                        st->rot_step += 1;
                    }
                }
            } else if(st->auto_spin) {
                st->rot_step += 1;
            }
        }

        vux_render_current(st);
        furi_mutex_release(st->mutex);
        view_port_update(view_port);
    }

    view_port_enabled_set(view_port, false);
    gui_remove_view_port(gui, view_port);
    furi_record_close(RECORD_GUI);
    view_port_free(view_port);
    furi_message_queue_free(event_queue);
    furi_mutex_free(st->mutex);
    free(st);
    return 0;
}
