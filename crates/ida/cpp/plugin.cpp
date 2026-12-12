#include <ida.hpp>
#include <idp.hpp>
#include <kernwin.hpp>
#include <loader.hpp>

static_assert(IDP_INTERFACE_VERSION == 900, "update the PLUGIN definition in src/plugin.rs");
static_assert(sizeof(plugin_t) == 64, "update the PLUGIN definition in src/plugin.rs");
static_assert(offsetof(plugin_t, wanted_hotkey) == 56,
              "update the PLUGIN definition in src/plugin.rs");

struct ffi_action_t {
    const char* name;
    const char* label;
    const char* shortcut;
    const char* tooltip;
    const char* replaces;
    void (*activate)(uint64 address);
    bool in_popup;
};

struct ffi_plugin_info_t {
    const char* menu_name;
    const char* menu_label;
    const char* menu_parent;
    const char* menu_path;
    const char* popup_path;
    const ffi_action_t* actions;
    size_t action_count;
};

struct action_t : public action_handler_t {
    const ffi_action_t* action;

    explicit action_t(const ffi_action_t* action)
        : action(action) {}

    int idaapi activate(action_activation_ctx_t* ctx) override {
        action->activate(ctx->cur_ea != BADADDR ? ctx->cur_ea : get_screen_ea());
        return 0;
    }

    action_state_t idaapi update(action_update_ctx_t*) override {
        return AST_ENABLE_ALWAYS;
    }
};

struct plugin_ctx_t : public plugmod_t, public event_listener_t {
    const ffi_plugin_info_t* info;
    qvector<action_t*> handlers;
    qvector<qstring> displaced_shortcuts;
    qvector<bool> displaced;

    explicit plugin_ctx_t(const ffi_plugin_info_t* info)
        : info(info) {
        displaced_shortcuts.resize(info->action_count);
        displaced.resize(info->action_count, false);

        for (size_t i = 0; i < info->action_count; ++i) {
            const ffi_action_t* action = &info->actions[i];
            action_t* handler = new action_t(action);
            handlers.push_back(handler);

            const action_desc_t desc = ACTION_DESC_LITERAL_PLUGMOD(action->name,
                                                                   action->label,
                                                                   handler,
                                                                   this,
                                                                   action->shortcut,
                                                                   action->tooltip,
                                                                   -1);

            register_action(desc);
        }

        install_menu();
        claim_shortcuts();
        hook_event_listener(HT_UI, this);
    }

    ~plugin_ctx_t() override {
        unhook_event_listener(HT_UI, this);

        for (size_t i = 0; i < info->action_count; ++i) {
            unregister_action(info->actions[i].name);
        }

        release_shortcuts();
        delete_menu(info->menu_name);

        for (action_t* handler : handlers) {
            delete handler;
        }
    }

    void install_menu() {
        delete_menu(info->menu_name);
        create_menu(info->menu_name, info->menu_label, info->menu_parent);

        for (size_t i = 0; i < info->action_count; ++i) {
            attach_action_to_menu(info->menu_path, info->actions[i].name, SETMENU_APP);
        }
    }

    void claim_shortcuts() {
        for (size_t i = 0; i < info->action_count; ++i) {
            const ffi_action_t& action = info->actions[i];
            if (action.replaces == nullptr || action.shortcut == nullptr) {
                continue;
            }

            qstring current;
            if (!get_action_shortcut(&current, action.replaces) || current != action.shortcut) {
                continue;
            }

            if (!displaced[i]) {
                displaced_shortcuts[i] = current;
                displaced[i] = true;
            }

            update_action_shortcut(action.replaces, "");
            update_action_shortcut(action.name, action.shortcut);
        }
    }

    void release_shortcuts() {
        for (size_t i = 0; i < info->action_count; ++i) {
            qstring current;
            const char* replaces = info->actions[i].replaces;

            if (displaced[i] && get_action_shortcut(&current, replaces) && current.empty()) {
                update_action_shortcut(replaces, displaced_shortcuts[i].c_str());
            }
        }
    }

    bool idaapi run(size_t arg) override {
        if (arg >= info->action_count) {
            return false;
        }

        info->actions[arg].activate(get_screen_ea());
        return true;
    }

    ssize_t idaapi on_event(ssize_t code, va_list va) override {
        if (code == ui_ready_to_run) {
            install_menu();
            claim_shortcuts();
            return 0;
        }

        if (code != ui_finish_populating_widget_popup) {
            return 0;
        }

        TWidget* widget = va_arg(va, TWidget*);
        TPopupMenu* popup = va_arg(va, TPopupMenu*);
        const twidget_type_t type = get_widget_type(widget);

        if (type != BWN_DISASM && type != BWN_PSEUDOCODE) {
            return 0;
        }

        for (size_t i = 0; i < info->action_count; ++i) {
            if (info->actions[i].in_popup) {
                attach_action_to_popup(widget, popup, info->actions[i].name, info->popup_path);
            }
        }

        return 0;
    }
};

extern "C" plugmod_t* ffi_plugin_create(const ffi_plugin_info_t* info) {
    return new plugin_ctx_t(info);
}
