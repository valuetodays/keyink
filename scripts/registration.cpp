// Disposable Windows CI only. Neither profile may become the default TIP.
#include <windows.h>
#include <msctf.h>
#include <psapi.h>
#include <chrono>
#pragma comment(lib, "psapi.lib")
#include <wrl/client.h>
#include <cstdio>
#include <cstring>
#include <stdexcept>
#include <string>
#include <string_view>
#include <filesystem>

using Microsoft::WRL::ComPtr;
namespace {
#ifdef KEYINK_PRODUCT
constexpr GUID service{0x3b9a748e, 0x539a, 0x48be, {0x81,0xaa,0x2d,0x5e,0xe7,0x07,0xf5,0x20}};
constexpr GUID profile{0xeb50cbdb, 0xd9ec, 0x4b6c, {0xa4,0xa7,0xb3,0x07,0x8f,0x5d,0x5e,0x00}};
constexpr LANGID language = 0x0804;
constexpr wchar_t label[] = L"KeyInk Wubi 86";
constexpr wchar_t cls[] = L"CLSID\\{3B9A748E-539A-48BE-81AA-2D5EE707F520}";
const std::wstring machine = std::wstring(L"SOFTWARE\\Classes\\") + cls;
const std::wstring server = machine + L"\\InprocServer32";
constexpr wchar_t tip[] = L"SOFTWARE\\Microsoft\\CTF\\TIP\\{3B9A748E-539A-48BE-81AA-2D5EE707F520}";
#else
constexpr GUID service{0xa8c9f20e, 0x680b, 0x4ab8, {0x8a,0xa5,0xf8,0xbe,0x0f,0xa8,0xd6,0x41}};
constexpr GUID profile{0xfd70dc31, 0xfb3a, 0x454e, {0xa7,0x88,0x57,0x03,0x76,0xe4,0x93,0xbe}};
constexpr LANGID language = 0x0804;
constexpr wchar_t label[] = L"KeyInk isolated CI probe";
constexpr wchar_t cls[] = L"CLSID\\{A8C9F20E-680B-4AB8-8AA5-F8BE0FA8D641}";
const std::wstring machine = std::wstring(L"SOFTWARE\\Classes\\") + cls;
const std::wstring server = machine + L"\\InprocServer32";
constexpr wchar_t tip[] = L"SOFTWARE\\Microsoft\\CTF\\TIP\\{A8C9F20E-680B-4AB8-8AA5-F8BE0FA8D641}";
#endif

void require(bool ok, const char* what) {
    if (!ok) {
        throw std::runtime_error(what);
    }
}
void check(HRESULT hr, const char* what) {
    if (hr != S_OK) {
        std::fprintf(stderr, "%s hr=0x%08lx\n", what, static_cast<unsigned long>(hr));
        throw std::runtime_error(what);
    }
}
bool hosted(const wchar_t* key, const wchar_t* expected) {
    wchar_t value[64]{};
    DWORD n = GetEnvironmentVariableW(key, value, 64);
    return n > 0 && n < 64 && wcscmp(value, expected) == 0;
}
bool absent(HKEY root, const wchar_t* path) {
    HKEY handle = nullptr;
    auto result = RegOpenKeyExW(root, path, 0, KEY_READ, &handle);
    if (result == ERROR_SUCCESS) {
        RegCloseKey(handle);
        return false;
    }
    require(result == ERROR_FILE_NOT_FOUND, "registry read denied or unexpected error");
    return true;
}
struct Key {
    HKEY handle = nullptr;
    explicit Key(const std::wstring& path) {
        DWORD action = 0;
        require(RegCreateKeyExW(HKEY_LOCAL_MACHINE, path.c_str(), 0, nullptr, 0,
            KEY_SET_VALUE, nullptr, &handle, &action) == ERROR_SUCCESS, "create COM key");
        if (action != REG_CREATED_NEW_KEY) {
            RegCloseKey(handle);
            throw std::runtime_error("existing COM registration");
        }
    }
    Key(const Key&) = delete;
    Key& operator=(const Key&) = delete;
    ~Key() { RegCloseKey(handle); }
    void write(const wchar_t* name, const std::wstring& value) {
        DWORD bytes = static_cast<DWORD>((value.size() + 1) * sizeof(wchar_t));
        require(RegSetValueExW(handle, name, 0, REG_SZ,
            reinterpret_cast<const BYTE*>(value.c_str()), bytes) == ERROR_SUCCESS, "write COM value");
    }
};

struct Injected {};
struct Registration {
    ComPtr<ITfInputProcessorProfiles> profiles;
    ComPtr<ITfCategoryMgr> categories;
    bool root = false, inproc = false, registered = false, keyboard = false, added = false;
    bool ownsUserState = false;
    Registration() {
        check(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr, CLSCTX_INPROC_SERVER,
            IID_PPV_ARGS(&profiles)), "profiles manager");
        check(CoCreateInstance(CLSID_TF_CategoryMgr, nullptr, CLSCTX_INPROC_SERVER,
            IID_PPV_ARGS(&categories)), "category manager");
    }
    void clean_state() {
        require(absent(HKEY_CLASSES_ROOT, cls) && absent(HKEY_LOCAL_MACHINE, machine.c_str())
            && absent(HKEY_LOCAL_MACHINE, tip) && absent(HKEY_CURRENT_USER, tip),
            "existing or residual registration");
    }
    void verify_conflict(const std::wstring& path) {
        // A second transaction must leave the first one's installation intact.
        Registration other;
        bool refused = false;
        try {
            other.install(path, 0);
        } catch (const std::runtime_error&) {
            refused = true;
        }
        require(refused && other.remove(), "existing registration was not protected");
        readback();
    }
    void readback() {
        ComPtr<ITfTextInputProcessor> processor;
        check(CoCreateInstance(service, nullptr, CLSCTX_INPROC_SERVER,
            IID_PPV_ARGS(&processor)), "registered COM activation");
        GUID found{};
        const GUID* list[] = {&GUID_TFCAT_TIP_KEYBOARD};
        check(categories->FindClosestCategory(service, &found, list, 1), "category readback");
        require(found == GUID_TFCAT_TIP_KEYBOARD, "unexpected category");
        verify_description();
    }
    void verify_description() {
        BSTR actual = nullptr;
        HRESULT hr = profiles->GetLanguageProfileDescription(service, language, profile, &actual);
        bool same = actual && std::wstring_view(actual, SysStringLen(actual)) == label;
        SysFreeString(actual);
        check(hr, "profile readback");
        require(same, "profile description changed");
    }
#ifdef KEYINK_PRODUCT
    std::wstring journal;
    int interrupt_at = 0;
#endif
    void checkpoint(int step, int fault) {
#ifdef KEYINK_PRODUCT
        if (!journal.empty()) {
            const auto value = journal + std::to_wstring(step);
            const auto size = static_cast<DWORD>((value.size() + 1) * sizeof(wchar_t));
            require(RegSetKeyValueW(HKEY_LOCAL_MACHINE, machine.c_str(), L"KeyInkTestTransaction",
                REG_SZ, value.c_str(), size) == ERROR_SUCCESS, "record registration stage");
            if (step == interrupt_at) {
                // Exit the disposable test process without C++ stack unwinding.
                ExitProcess(73);
            }
        }
#endif
        constexpr int original[] = {0, 5, 6, 1, 2, 3, 4};
        if (fault == original[step]) {
            throw Injected{};
        }
    }
    void install(const std::wstring& path, int fault) {
        if (added) {
            readback();
            return;
        }
        clean_state();
        {
            Key parent(machine);
            root = true;
            checkpoint(1, fault);
            Key entry(server);
            inproc = true;
            checkpoint(2, fault);
            entry.write(nullptr, path);
            entry.write(L"ThreadingModel", L"Apartment");
        }
        checkpoint(3, fault);
        check(profiles->Register(service), "register TIP");
        registered = true;
        // clean_state() established absence of this exact test CLSID under HKCU.
        ownsUserState = true;
        checkpoint(4, fault);
        check(categories->RegisterCategory(service, GUID_TFCAT_TIP_KEYBOARD, service), "keyboard category");
        keyboard = true;
        checkpoint(5, fault);
        check(profiles->AddLanguageProfile(service, language, profile, label,
            static_cast<ULONG>(wcslen(label)), nullptr, 0, 0), "add profile");
        added = true;
        checkpoint(6, fault);
        readback();
    }
    // Reverse only completed steps. Continue cleanup even if one removal fails.
    bool remove() noexcept {
        if (added && profiles->RemoveLanguageProfile(service, language, profile) == S_OK) {
            added = false;
        }
        if (keyboard && categories->UnregisterCategory(service, GUID_TFCAT_TIP_KEYBOARD, service) == S_OK) {
            keyboard = false;
        }
        if (registered && profiles->Unregister(service) == S_OK) {
            registered = false;
        }
        if (ownsUserState && !registered) {
            const LSTATUS status = RegDeleteTreeW(HKEY_CURRENT_USER, tip);
            if (status == ERROR_SUCCESS) {
                std::puts("registration removed run-owned HKCU TIP");
                ownsUserState = false;
            } else if (status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND) {
                ownsUserState = false;
            }
        }
        if (inproc && RegDeleteKeyW(HKEY_LOCAL_MACHINE, server.c_str()) == ERROR_SUCCESS) {
            inproc = false;
        }
        if (root && RegDeleteKeyW(HKEY_LOCAL_MACHINE, machine.c_str()) == ERROR_SUCCESS) {
            root = false;
        }
        return !(root || inproc || registered || keyboard || added || ownsUserState);
    }
    ~Registration() {
        if (!remove()) {
            std::fprintf(stderr, "registration cleanup incomplete\n");
        }
    }
};

#ifdef KEYINK_PRODUCT
// Only the disposable runner uses this protocol. Do not infer ownership from
// a known CLSID or a filename. No untrusted registry value becomes a path.
struct ForeignTransaction {};

std::wstring transaction_id(const std::wstring& dll) {
    wchar_t id[33]{};
    require(GetEnvironmentVariableW(L"KEYINK_TEST_TRANSACTION", id, 33) == 32,
        "missing transaction identity");
    require(std::wstring_view(id).find_first_not_of(L"0123456789abcdef") == std::wstring_view::npos,
        "invalid transaction identity");
    return std::wstring(L"keyink-ci-v1|") + id + L"|" + dll + L"|";
}

std::wstring read_string(const std::wstring& path, const wchar_t* name) {
    // Use the byte count actually copied, not the capacity estimate.
    DWORD bytes = 65536;
    std::wstring value(bytes / sizeof(wchar_t), L'\0');
    require(RegGetValueW(HKEY_LOCAL_MACHINE, path.c_str(), name, RRF_RT_REG_SZ,
        nullptr, value.data(), &bytes) == ERROR_SUCCESS, "read registration string");
    require(bytes >= sizeof(wchar_t) && bytes <= 65536 && bytes % sizeof(wchar_t) == 0,
        "malformed registration size");
    value.resize(bytes / sizeof(wchar_t));
    require(value.back() == L'\0', "unterminated registration string");
    value.pop_back();
    return value;
}

void verify_shape(const std::wstring& path, DWORD children, DWORD values) {
    HKEY key = nullptr;
    require(RegOpenKeyExW(HKEY_LOCAL_MACHINE, path.c_str(), 0, KEY_READ, &key)
        == ERROR_SUCCESS, "missing registration key");
    DWORD subkeys = 0, entries = 0;
    const auto status = RegQueryInfoKeyW(key, nullptr, nullptr, nullptr, &subkeys, nullptr,
        nullptr, &entries, nullptr, nullptr, nullptr, nullptr);
    RegCloseKey(key);
    require(status == ERROR_SUCCESS && children == subkeys && values == entries,
        "unexpected registration contents");
}

void recover(const std::wstring& dll, bool repeat) {
    const auto prefix = transaction_id(dll);
    Registration state;
    if (absent(HKEY_LOCAL_MACHINE, machine.c_str())) {
        require(repeat, "missing interrupted installation");
        state.clean_state();
        return;
    }
    require(!repeat, "recovery left the class registered");
    const auto record = read_string(machine, L"KeyInkTestTransaction");
    if (record.size() != prefix.size() + 1 || record.compare(0, prefix.size(), prefix) != 0) {
        throw ForeignTransaction{};
    }
    const int step = record.back() - L'0';
    require(step >= 1 && step <= 6, "invalid recovery step");
    require(absent(HKEY_CURRENT_USER, machine.c_str()), "user COM override");
    verify_shape(machine, step >= 2 ? 1u : 0u, 1);
    if (step >= 2) {
        verify_shape(server, 0, step >= 3 ? 2u : 0u);
    }
    if (step >= 3) {
        require(read_string(server, nullptr) == dll &&
            read_string(server, L"ThreadingModel") == L"Apartment", "changed COM target");
    }
    if (step < 4) {
        require(absent(HKEY_LOCAL_MACHINE, tip) && absent(HKEY_CURRENT_USER, tip),
            "unexpected TIP");
    } else {
        require(!absent(HKEY_LOCAL_MACHINE, tip), "missing registered TIP");
    }
    if (step >= 5) {
        GUID found{};
        const GUID* list[] = {&GUID_TFCAT_TIP_KEYBOARD};
        check(state.categories->FindClosestCategory(service, &found, list, 1), "recovery category");
        require(found == GUID_TFCAT_TIP_KEYBOARD, "wrong recovery category");
    }
    if (step == 6) {
        state.verify_description();
    }
    // Arm the destructor only after all identity and shape checks passed.
    state.root = true;
    state.inproc = step >= 2;
    state.registered = step >= 4;
    state.keyboard = step >= 5;
    state.added = step == 6;
    require(state.remove(), "interrupted installation cleanup");
    state.clean_state();
}
#endif

#ifndef KEYINK_PRODUCT
// SDK-typed synthetic document. No OS keyboard events or user text.
constexpr GUID marker{0x441234c1, 0xa597, 0x45d0, {0x98,0x22,0x11,0x35,0xaa,0x4c,0x14,0x5f}};
class Document final : public ITfContext, public ITfInsertAtSelection {
public:
    ULONG refs = 1;
    bool allowed = true;
    enum class Mode { Normal, Deny, Refuse, Duplicate, Late, LoseFocus };
    Mode mode = Mode::Normal;
    ComPtr<ITfEditSession> delayed;
    ITfKeyEventSink* events = nullptr;
    unsigned requests = 0, writes = 0;
    wchar_t value = 0;
    static constexpr TfEditCookie cookie = 314;
    HRESULT STDMETHODCALLTYPE InsertTextAtSelection(TfEditCookie ec, DWORD flags,
            const WCHAR* text, LONG count, ITfRange** range) override {
        if (ec != cookie || flags != TF_IAS_NOQUERY || !text || count != 1 || range) {
            return E_INVALIDARG;
        }
        if (mode == Mode::Refuse) {
            return E_ACCESSDENIED;
        }
        value = *text;
        ++writes;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE InsertEmbeddedAtSelection(TfEditCookie, DWORD, IDataObject*, ITfRange**) override {
        return E_NOTIMPL;
    }
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID id, void** out) override {
        if (!out) {
            return E_POINTER;
        }
        *out = nullptr;
        if (id == __uuidof(ITfInsertAtSelection)) {
            *out = static_cast<ITfInsertAtSelection*>(this);
            AddRef();
            return S_OK;
        }
        if (id == IID_IUnknown || id == __uuidof(ITfContext) || (allowed && id == marker)) {
            *out = static_cast<ITfContext*>(this);
            AddRef();
            return S_OK;
        }
        return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return ++refs; }
    ULONG STDMETHODCALLTYPE Release() override { return --refs; }
    HRESULT STDMETHODCALLTYPE RequestEditSession(TfClientId id, ITfEditSession* edit,
            DWORD flags, HRESULT* result) override {
        if (!id || !edit || !result || flags != (TF_ES_SYNC | TF_ES_READWRITE)) {
            return E_INVALIDARG;
        }
        ++requests;
        *result = E_FAIL;
        if (mode == Mode::Deny) {
            return E_ACCESSDENIED;
        }
        if (mode == Mode::Late) {
            delayed = edit;
            *result = TF_E_SYNCHRONOUS;
            return S_OK;
        }
        if (mode == Mode::LoseFocus) {
            events->OnSetFocus(FALSE);
        }
        ComPtr<ITfEditSession> held;
        HRESULT hr = edit->QueryInterface(IID_PPV_ARGS(&held));
        if (FAILED(hr)) {
            return hr;
        }
        *result = held->DoEditSession(cookie);
        if (mode == Mode::Duplicate && held->DoEditSession(cookie) == S_OK) {
            return E_UNEXPECTED;
        }
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE InWriteSession(TfClientId, BOOL*) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE GetSelection(TfEditCookie, ULONG, ULONG, TF_SELECTION*, ULONG*) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE SetSelection(TfEditCookie, ULONG, const TF_SELECTION*) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE GetStart(TfEditCookie, ITfRange**) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE GetEnd(TfEditCookie, ITfRange**) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE GetActiveView(ITfContextView**) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE EnumViews(IEnumTfContextViews**) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE GetStatus(TF_STATUS*) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE GetProperty(REFGUID, ITfProperty**) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE GetAppProperty(REFGUID, ITfReadOnlyProperty**) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE TrackProperties(const GUID**, ULONG, const GUID**, ULONG, ITfReadOnlyProperty**) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE EnumProperties(IEnumTfProperties**) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE GetDocumentMgr(ITfDocumentMgr**) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE CreateRangeBackup(TfEditCookie, ITfRange*, ITfRangeBackup**) override { return E_NOTIMPL; }
};

#endif

// Destructors run during injected failures. Surface any failed cleanup to CI.
bool teardown_failed = false;

struct ActiveProfile {
    ComPtr<ITfInputProcessorProfiles> profiles;
    ComPtr<ITfInputProcessorProfileMgr> api;
    LANGID lang = 0;
    bool added = false;
    bool active = false;
    void start() {
        check(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr, CLSCTX_INPROC_SERVER,
            IID_PPV_ARGS(&profiles)), "profile manager");
        check(profiles.As(&api), "profile management");
        check(profiles->GetCurrentLanguage(&lang), "current test language");
        if (lang != language) {
            check(profiles->AddLanguageProfile(service, lang, profile, label,
                static_cast<ULONG>(wcslen(label)), nullptr, 0, 0), "temporary matching language");
            added = true;
        }
        check(api->ActivateProfile(TF_PROFILETYPE_INPUTPROCESSOR, lang, service, profile,
            nullptr, TF_IPPMF_ENABLEPROFILE), "activate thread profile");
        active = true;
    }
    void stop() {
        if (active) {
            check(api->DeactivateProfile(TF_PROFILETYPE_INPUTPROCESSOR, lang, service, profile,
                nullptr, TF_IPPMF_DISABLEPROFILE), "deactivate thread profile");
            active = false;
        }
        if (added) {
            check(profiles->RemoveLanguageProfile(service, lang, profile), "remove temporary profile");
            added = false;
        }
    }
    ~ActiveProfile() {
        try {
            stop();
        } catch (...) {
            teardown_failed = true;
            std::fputs("profile cleanup failed\n", stderr);
        }
    }
};

struct ThreadGuard {
    ITfThreadMgr* manager;
    ~ThreadGuard() {
        if (manager && manager->Deactivate() != S_OK) {
            teardown_failed = true;
        }
    }
};

#ifdef KEYINK_PRODUCT
struct Memory {
    long long private_kib;
    long long working_kib;
};

Memory memory_sample() {
    PROCESS_MEMORY_COUNTERS_EX counters{};
    counters.cb = static_cast<DWORD>(sizeof(counters));
    require(GetProcessMemoryInfo(GetCurrentProcess(),
        reinterpret_cast<PROCESS_MEMORY_COUNTERS*>(&counters), counters.cb) != FALSE,
        "process memory sample");
    return {static_cast<long long>(counters.PrivateUsage / 1024),
        static_cast<long long>(counters.WorkingSetSize / 1024)};
}

// One activation per fresh process. Registration and COM creation are
// deliberately outside the measured interval. No KeyInkBindSnapshot call.
void measure_registered(const std::wstring& dll) {
    Registration transaction;
    transaction.install(dll, 0);
    ComPtr<ITfThreadMgr> manager;
    check(CoCreateInstance(CLSID_TF_ThreadMgr, nullptr, CLSCTX_INPROC_SERVER,
        IID_PPV_ARGS(&manager)), "sample thread manager");
    TfClientId app = TF_CLIENTID_NULL;
    check(manager->Activate(&app), "sample thread activation");
    ThreadGuard thread{manager.Get()};
    ComPtr<ITfClientId> ids;
    check(manager.As(&ids), "client id manager");
    TfClientId client = TF_CLIENTID_NULL;
    check(ids->GetClientId(service, &client), "sample client id");
    require(client != TF_CLIENTID_NULL, "empty client id");
    ComPtr<ITfTextInputProcessor> processor;
    check(CoCreateInstance(service, nullptr, CLSCTX_INPROC_SERVER,
        IID_PPV_ARGS(&processor)), "sample processor");
    HMODULE module = GetModuleHandleW(L"keyink_tsf.dll");
    require(module != nullptr, "sample module");
    wchar_t path[32768]{};
    const DWORD size = GetModuleFileNameW(module, path, 32768);
    require(size > 0 && size < 32768 && std::filesystem::equivalent(path, dll),
        "wrong sample module");
    using Status = HRESULT (WINAPI*)(ITfTextInputProcessor*);
    const auto address = GetProcAddress(module, "KeyInkSnapshotStatus");
    require(address != nullptr, "missing snapshot status");
    Status status = nullptr;
    static_assert(sizeof(status) == sizeof(address));
    std::memcpy(&status, &address, sizeof(status));

    using Clock = std::chrono::steady_clock;
    const Memory before = memory_sample();
    const auto begin = Clock::now();
    check(processor->Activate(manager.Get(), client), "sample processor activation");
    const auto activated = Clock::now();
    HRESULT ready = status(processor.Get());
    while (ready == 0 && Clock::now() - begin < std::chrono::seconds(10)) {
        Sleep(1);
        ready = status(processor.Get());
    }
    const auto observed = Clock::now();
    const Memory after = memory_sample();
    check(processor->Deactivate(), "sample processor deactivation");
    processor.Reset();
    check(manager->Deactivate(), "sample thread deactivation");
    thread.manager = nullptr;
    require(ready == 1, "automatic snapshot unavailable");
    require(transaction.remove(), "sample rollback");
    transaction.clean_state();
    const auto micros = [](Clock::duration elapsed) {
        return std::chrono::duration_cast<std::chrono::microseconds>(elapsed).count();
    };
    std::printf("SAMPLE %lld %lld %lld %lld\n", micros(activated - begin), micros(observed - begin),
        after.private_kib - before.private_kib, after.working_kib - before.working_kib);
}

void exercise_product(const std::wstring& expected, int fault) {
    HMODULE module = GetModuleHandleW(L"keyink_tsf.dll");
    require(module != nullptr, "registered product not loaded");
    wchar_t path[32768]{};
    const DWORD size = GetModuleFileNameW(module, path, 32768);
    require(size > 0 && size < 32768 && std::filesystem::equivalent(expected, path),
        "COM loaded unexpected binary");
    require(GetProcAddress(module, "KeyInkProbeSink") == nullptr, "probe export on product");
    require(GetProcAddress(module, "KeyInkBindSnapshot") != nullptr, "missing product export");

    ComPtr<ITfThreadMgr> manager;
    check(CoCreateInstance(CLSID_TF_ThreadMgr, nullptr, CLSCTX_INPROC_SERVER,
        IID_PPV_ARGS(&manager)), "product thread manager");
    TfClientId client = TF_CLIENTID_NULL;
    check(manager->Activate(&client), "product thread activation");
    ThreadGuard thread{manager.Get()};
    ActiveProfile activation;
    activation.start();
    ComPtr<ITfKeystrokeMgr> keyboard;
    check(manager.As(&keyboard), "product keystroke manager");
    CLSID foreground{};
    check(keyboard->GetForeground(&foreground), "product foreground");
    require(foreground == service, "wrong foreground service");
    if (fault == 7) {
        throw Injected{};
    }
    activation.stop();
    check(manager->Deactivate(), "product thread deactivation");
    thread.manager = nullptr;
    std::puts("P03.06C DLL identity/foreground/deactivate OK");
}

#else
void exercise_keys() {
    Document a, b;
    ComPtr<ITfThreadMgr> manager;
    check(CoCreateInstance(CLSID_TF_ThreadMgr, nullptr, CLSCTX_INPROC_SERVER,
        IID_PPV_ARGS(&manager)), "thread manager");
    TfClientId client = TF_CLIENTID_NULL;
    check(manager->Activate(&client), "thread activation");
    ThreadGuard thread{manager.Get()};
    ActiveProfile activation;
    activation.start();
    ComPtr<ITfKeystrokeMgr> keyboard;
    check(manager.As(&keyboard), "keystroke manager");
    CLSID foreground{};
    check(keyboard->GetForeground(&foreground), "foreground");
    require(foreground == service, "probe not foreground");
    HMODULE module = GetModuleHandleW(L"keyink_tsf_probe.dll");
    require(module != nullptr, "probe not loaded");
    using Lookup = HRESULT (WINAPI*)(ITfKeyEventSink**);
    auto address = GetProcAddress(module, "KeyInkProbeSink");
    require(address != nullptr, "test sink access");
    Lookup lookup = nullptr;
    static_assert(sizeof(address) == sizeof(lookup));
    std::memcpy(&lookup, &address, sizeof(lookup));
    ComPtr<ITfKeyEventSink> sink;
    check(lookup(sink.GetAddressOf()), "lookup active sink");
    ComPtr<ITfTextInputProcessor> processor;
    check(sink.As(&processor), "query processor");
    ComPtr<IUnknown> first, second;
    check(processor.As(&first), "processor identity");
    check(sink.As(&second), "sink identity");
    require(first.Get() == second.Get(), "sink must share IUnknown");
    BOOL eaten = TRUE;
    auto down = [&](Document& doc, WPARAM key, BOOL expected, LPARAM flags = 0) {
        eaten = !expected;
        check(sink->OnKeyDown(&doc, key, flags, &eaten), "key down");
        require(eaten == expected, "key decision");
    };
    auto prefix = [&]() {
        for (int i = 0; i < 4; ++i) {
            for (int repeat = 0; repeat < 2; ++repeat) {
                check(sink->OnTestKeyDown(&a, 'A', 0, &eaten), "test down");
                require(eaten, "probe must not advance");
            }
            down(a, 'A', TRUE);
            check(sink->OnTestKeyUp(&a, 'A', 0, &eaten), "test up");
            require(!eaten, "test up pass");
            check(sink->OnKeyUp(&a, 'A', 0, &eaten), "up");
            require(!eaten, "up pass");
        }
        check(sink->OnTestKeyDown(&a, VK_SPACE, 0, &eaten), "test space");
        require(eaten, "four keys ready");
    };

    check(sink->OnSetFocus(TRUE), "focus");
    require(sink->OnKeyDown(&a, 'A', 0, nullptr) == E_POINTER, "null result");
    a.allowed = false;
    down(a, 'A', FALSE);
    a.allowed = true;
    prefix();
    down(a, VK_ESCAPE, TRUE);
    down(a, VK_SPACE, FALSE);
    prefix();
    down(a, VK_BACK, TRUE);
    down(a, VK_SPACE, FALSE);
    prefix();
    down(b, VK_SPACE, FALSE);
    down(a, VK_SPACE, FALSE);
    prefix();
    check(sink->OnSetFocus(FALSE), "lose focus");
    down(a, 'A', FALSE);
    check(sink->OnSetFocus(TRUE), "restore focus");
    down(a, VK_SPACE, FALSE);
    down(a, 'A', FALSE, 1L << 29);
    down(a, 'X', FALSE);
    check(sink->OnPreservedKey(&a, GUID_NULL, &eaten), "preserved");
    require(!eaten, "preserved pass");
    a.events = sink.Get();
    require(a.requests == 0 && b.requests == 0, "probe issued unexpected edit");
    prefix();
    down(a, VK_SPACE, TRUE);
    require(a.writes == 1 && a.value == 0x5de5, "expected single U+5DE5");
    down(a, VK_SPACE, FALSE);
    for (auto mode : {Document::Mode::Deny, Document::Mode::Refuse, Document::Mode::LoseFocus,
                      Document::Mode::Late}) {
        a.mode = mode;
        prefix();
        down(a, VK_SPACE, FALSE);
        check(sink->OnSetFocus(TRUE), "restore after rejection");
        require(a.writes == 1, "unexpected failed edit");
    }
    a.mode = Document::Mode::Duplicate;
    prefix();
    require(a.delayed && a.delayed->DoEditSession(Document::cookie) != S_OK, "late callback");
    a.delayed.Reset();
    down(a, VK_SPACE, TRUE);
    require(a.writes == 2 && a.requests == 6 && b.writes == 0, "duplicate or missing edit");
    std::puts("edits normal/deny/refuse/focus/late/duplicate OK");
    // Host-style dispatch: TestKeyDown(false) means no subsequent KeyDown.
    auto send = [&](ITfContext* context, WPARAM key, LPARAM flags = 0) {
        BOOL accepted = FALSE;
        check(sink->OnTestKeyDown(context, key, flags, &accepted), "dispatch probe");
        if (accepted) {
            check(sink->OnKeyDown(context, key, flags, &accepted), "dispatch delivery");
        }
        return accepted != FALSE;
    };
    a.mode = Document::Mode::Normal;
    prefix();
    require(!send(&a, 'X') && !send(&a, VK_SPACE), "pass-through joined prefixes");
    prefix();
    require(!send(&a, 'A', 1L << 29) && !send(&a, VK_SPACE), "shortcut kept prefix");
    prefix();
    require(!send(&b, VK_SPACE) && !send(&a, VK_SPACE), "other document kept prefix");
    prefix();
    require(!send(nullptr, 'A') && !send(&a, VK_SPACE), "null document kept prefix");
    prefix();
    check(sink->OnPreservedKey(&a, GUID_NULL, &eaten), "preserved during composition");
    require(!eaten && !send(&a, VK_SPACE), "preserved key kept prefix");

    // Exercise Windows dispatch with a real, unmarked TSF document.
    ComPtr<ITfDocumentMgr> document;
    ComPtr<ITfContext> context;
    TfEditCookie cookie = 0;
    check(manager->CreateDocumentMgr(&document), "create document manager");
    check(document->CreateContext(client, 0, nullptr, &context, &cookie), "create TSF context");
    check(document->Push(context.Get()), "push TSF context");
    check(manager->SetFocus(document.Get()), "focus TSF document");
    require(!send(context.Get(), 'A'), "unmarked context must pass");
    check(keyboard->TestKeyDown('A', 1, &eaten), "system dispatch");
    require(!eaten, "unexpected system interception");
    check(manager->SetFocus(nullptr), "release document focus");
    check(document->Pop(TF_POPF_ALL), "pop TSF context");
    check(sink->OnSetFocus(TRUE), "resume synthetic host");

    for (unsigned sequence = 0; sequence < 32; ++sequence) {
        Document& target = sequence % 2 == 0 ? a : b;
        for (int key = 0; key < 4; ++key) {
            require(send(&target, 'A'), "prefix not consumed");
        }
        require(send(&target, VK_SPACE), "missing edit");
        require(!send(&target, VK_SPACE), "second space eaten");
        require(target.value == 0x5de5, "wrong committed value");
    }
    require(a.writes == 18 && b.writes == 16, "edit count or routing mismatch");
    require(a.requests == 22 && b.requests == 16, "unexpected request");
    std::puts("dispatch unmarked=pass cancellation=5 alternating=32/32 OK");
    prefix();
    activation.stop();
    down(a, 'A', FALSE);
    ComPtr<ITfKeyEventSink> stale;
    require(lookup(stale.GetAddressOf()) == E_UNEXPECTED && !stale, "stale active sink");
    require(a.refs == 1 && b.refs == 1, "context reference leak");
    check(manager->Deactivate(), "thread deactivation");
    thread.manager = nullptr;
    std::puts("keys subscription/identity/probe/focus/context/escape/shortcut/release OK");
}

#endif

#ifdef KEYINK_PRODUCT
void run(const std::string_view build, const std::string_view mode) {
    if (build == "verify-absent") {
        // A fresh process has no previously loaded in-process class factory.
        Registration state;
        state.clean_state();
        ComPtr<ITfTextInputProcessor> processor;
        const HRESULT hr = CoCreateInstance(service, nullptr, CLSCTX_INPROC_SERVER,
            IID_PPV_ARGS(&processor));
        require(hr == REGDB_E_CLASSNOTREG && !processor, "product still activatable");
        std::puts("P03.06C fresh process REGDB_E_CLASSNOTREG OK");
        return;
    }
    require(build == "debug" || build == "release", "unknown build");
    const auto file = std::filesystem::path(L"target") / build / L"keyink_tsf.dll";
    const auto dll = std::filesystem::canonical(file).wstring();
    if (mode == "measure") {
        measure_registered(dll);
        return;
    }
    if (mode == "recover" || mode == "repeat") {
        recover(dll, mode == "repeat");
        return;
    }
    if (!mode.empty()) {
        require(mode.size() == 11 && mode.substr(0, 10) == "interrupt-" &&
            mode.back() >= '1' && mode.back() <= '6', "unknown mode");
        Registration test;
        test.journal = transaction_id(dll);
        test.interrupt_at = mode.back() - '0';
        test.install(dll, 0);
        throw std::runtime_error("interruption not reached");
    }
    for (int fault : {5, 6, 1, 2, 3, 4, 7, 0, 0}) {
#else
void run() {
    const auto dll = std::filesystem::canonical(L"target/debug/keyink_tsf_probe.dll").wstring();
    for (int fault : {1, 2, 3, 4, 0, 0}) {
#endif
        Registration test;
        bool injected = false;
        try {
            test.install(dll, fault);
            test.install(dll, 0);
            test.verify_conflict(dll);
#ifdef KEYINK_PRODUCT
            exercise_product(dll, fault);
#else
            exercise_keys();
#endif
            std::puts("registration conflict=refused original=readable");
        } catch (const Injected&) {
            injected = true;
        }
        require(injected == (fault != 0), "fault checkpoint missed");
        require(test.remove(), "reverse cleanup");
        require(test.remove(), "repeat cleanup");
        test.clean_state();
        require(!teardown_failed, "thread or profile teardown failed");
        std::printf("registration checkpoint=%d cleanup=clean result=OK\n", fault);
    }
}
}

#ifdef KEYINK_PRODUCT
int main(int argc, char** argv) {
    if (argc != 2 && argc != 3) {
        return 2;
    }
#else
int main() {
#endif
    static_assert(sizeof(void*) == 8);
    if (!hosted(L"GITHUB_ACTIONS", L"true") || !hosted(L"KEYINK_RUNNER_ENVIRONMENT", L"github-hosted")) {
        std::fprintf(stderr, "requires a disposable GitHub-hosted runner\n");
        return 2;
    }
    HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    if (FAILED(hr)) {
        return 3;
    }
    int status = 0;
    try {
#ifdef KEYINK_PRODUCT
        run(argv[1], argc == 3 ? argv[2] : "");
    } catch (const ForeignTransaction&) {
        status = 74;
#else
        run();
#endif
    } catch (const std::exception& error) {
        std::fprintf(stderr, "registration failed: %s\n", error.what());
        status = 1;
    }
    CoUninitialize();
    return status;
}
