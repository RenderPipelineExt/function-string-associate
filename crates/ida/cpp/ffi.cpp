#include <bytes.hpp>
#include <diskio.hpp>
#include <fixup.hpp>
#include <funcs.hpp>
#include <ida.hpp>
#include <idp.hpp>
#include <kernwin.hpp>
#include <nalt.hpp>
#include <name.hpp>
#include <segment.hpp>
#include <strlist.hpp>
#include <xref.hpp>

typedef void ffi_string_sink_t(void* context, const char* data, size_t length);
typedef void ffi_address_sink_t(void* context, uint64 address);

struct ffi_string_item_t {
    uint64 address;
    int32 length;
    int32 type;
};

static void emit(const qstring& text, ffi_string_sink_t* sink, void* context) {
    sink(context, text.c_str(), text.length());
}

static bool idaapi has_any_cmt(flags64_t flags, void*) {
    return has_cmt(flags);
}

extern "C" {

size_t ffi_segment_count() {
    return get_segm_qty();
}

bool ffi_segment(size_t index, uint64* start, uint64* end, uint8* permissions, uint8* type) {
    segment_info_t segment;
    if (!get_segment_info_by_num(&segment, int(index))) {
        return false;
    }

    *start = segment.start_ea;
    *end = segment.end_ea;
    *permissions = segment.get_perm();
    *type = segment.get_type();
    return true;
}

size_t ffi_read(uint64 address, uint8* buffer, size_t length) {
    if (length == 0) {
        return 0;
    }

    qvector<uint8> mask;
    mask.resize((length + 7) / 8);

    const ssize_t read = get_bytes(buffer, length, address, GMB_READALL, mask.begin());
    if (read <= 0) {
        return 0;
    }

    for (size_t i = 0; i < size_t(read); ++i) {
        if ((mask[i / 8] & (1 << (i % 8))) == 0) {
            return i;
        }
    }

    return size_t(read);
}

bool ffi_has_fixup(uint64 address) {
    fixup_data_t fixup;
    const ea_t source = fixup.get(address) ? ea_t(address) : get_prev_fixup_ea(address);

    if (source == BADADDR || !fixup.get(source)) {
        return false;
    }

    return address < source + fixup.calc_size();
}

void ffi_refs_to(uint64 address, bool from_code, ffi_address_sink_t* sink, void* context) {
    xrefblk_t xref;
    for (bool ok = xref.first_to(address, XREF_NOFLOW); ok; ok = xref.next_to()) {
        if (is_code(get_flags(xref.from)) == from_code) {
            sink(context, xref.from);
        }
    }
}

uint64 ffi_function_start(uint64 address) {
    return get_func_start(address);
}

void ffi_function_name(uint64 address, ffi_string_sink_t* sink, void* context) {
    qstring name;
    get_long_name(&name, address);
    emit(name, sink, context);
}

void ffi_short_name(uint64 address, ffi_string_sink_t* sink, void* context) {
    qstring name;
    get_name(&name, address, GN_DEMANGLED | GN_SHORT);
    emit(name, sink, context);
}

void ffi_root_filename(ffi_string_sink_t* sink, void* context) {
    char name[QMAXPATH];
    if (get_root_filename(name, sizeof(name)) > 0) {
        sink(context, name, qstrlen(name));
    }
}

size_t ffi_address_size() {
    return inf_is_64bit() ? 8 : 4;
}

size_t ffi_function_count() {
    return get_func_qty();
}

uint64 ffi_function_by_index(size_t index) {
    return get_func_ea_by_num(index);
}

bool ffi_is_function_start(uint64 address) {
    return is_function_entry(address);
}

void ffi_comment(uint64 address, bool repeatable, ffi_string_sink_t* sink, void* context) {
    qstring comment;
    if (get_cmt(&comment, address, repeatable) > 0) {
        emit(comment, sink, context);
    }
}

bool ffi_set_comment(uint64 address, const char* comment, bool repeatable) {
    return set_cmt(address, comment, repeatable);
}

void ffi_function_comment(uint64 address, bool repeatable, ffi_string_sink_t* sink, void* context) {
    qstring comment;
    if (get_func_cmt_ea(&comment, address, repeatable) > 0) {
        emit(comment, sink, context);
    }
}

bool ffi_set_function_comment(uint64 address, const char* comment, bool repeatable) {
    return set_func_cmt_ea(address, comment, repeatable);
}

void ffi_commented_addresses(ffi_address_sink_t* sink, void* context) {
    const ea_t end = inf_get_max_ea();
    ea_t address = inf_get_min_ea();

    if (has_cmt(get_flags(address))) {
        sink(context, address);
    }

    while ((address = next_that(address, end, has_any_cmt)) != BADADDR) {
        sink(context, address);
    }
}

size_t ffi_build_string_list() {
    build_strlist();
    return get_strlist_qty();
}

bool ffi_string_item(size_t index, ffi_string_item_t* item) {
    string_info_t info;
    if (!get_strlist_item(&info, index)) {
        return false;
    }

    *item = {info.ea, info.length, info.type};
    return true;
}

void ffi_string_contents(const ffi_string_item_t* item, ffi_string_sink_t* sink, void* context) {
    qstring contents;
    if (get_strlit_contents(&contents, item->address, item->length, item->type) > 0) {
        emit(contents, sink, context);
    }
}

void ffi_user_directory(ffi_string_sink_t* sink, void* context) {
    const char* directory = get_user_idadir();
    sink(context, directory, qstrlen(directory));
}

void ffi_message(const char* text) {
    msg("%s", text);
}

void ffi_info(const char* text) {
    info("%s", text);
}

void ffi_warning(const char* text) {
    warning("%s", text);
}

void ffi_show_wait_box(const char* text) {
    show_wait_box("%s", text);
}

void ffi_replace_wait_box(const char* text) {
    replace_wait_box("%s", text);
}

void ffi_hide_wait_box() {
    hide_wait_box();
}

bool ffi_user_cancelled() {
    return user_cancelled();
}

void ffi_request_refresh() {
    refresh_idaview_anyway();
}

qstring* ffi_qstring_new(const char* data, size_t length) {
    return new qstring(data, length);
}

void ffi_qstring_read(const qstring* text, ffi_string_sink_t* sink, void* context) {
    emit(*text, sink, context);
}

void ffi_qstring_free(qstring* text) {
    delete text;
}

qstrvec_t* ffi_qstrvec_new() {
    return new qstrvec_t;
}

void ffi_qstrvec_push(qstrvec_t* items, const char* data, size_t length) {
    items->push_back(qstring(data, length));
}

void ffi_qstrvec_free(qstrvec_t* items) {
    delete items;
}

textctrl_info_t* ffi_textctrl_new(const char* data, size_t length) {
    textctrl_info_t* text = new textctrl_info_t;
    text->cb = sizeof(textctrl_info_t);
    text->text = qstring(data, length);
    text->flags = TXTF_FIXEDFONT;
    text->tabsize = 4;
    return text;
}

void ffi_textctrl_read(const textctrl_info_t* text, ffi_string_sink_t* sink, void* context) {
    emit(text->text, sink, context);
}

void ffi_textctrl_free(textctrl_info_t* text) {
    delete text;
}

int ffi_ask_form(const char* form, void* const* args, size_t count) {
    void* a[16] = {};
    for (size_t i = 0; i < count && i < qnumber(a); ++i) {
        a[i] = args[i];
    }

    return ask_form(form,
                    a[0],
                    a[1],
                    a[2],
                    a[3],
                    a[4],
                    a[5],
                    a[6],
                    a[7],
                    a[8],
                    a[9],
                    a[10],
                    a[11],
                    a[12],
                    a[13],
                    a[14],
                    a[15]);
}
}
