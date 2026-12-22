// Windows Shell behavior probe. All source paths are generated inside a fresh TEMP fixture.
#include <windows.h>
#include <shobjidl.h>
#include <wrl.h>

#include <filesystem>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <string>

namespace fs = std::filesystem;
using Microsoft::WRL::ComPtr;
using Microsoft::WRL::Make;
using Microsoft::WRL::RuntimeClass;
using Microsoft::WRL::RuntimeClassFlags;
using Microsoft::WRL::ClassicCom;

enum class Case { Baseline, DenyDelete, ReplaceLeaf, RedirectParent };

bool HasText(const fs::path& path, const char* expected);

struct Probe : RuntimeClass<RuntimeClassFlags<ClassicCom>, IFileOperationProgressSink> {
    Case scenario = Case::Baseline;
    fs::path source;
    fs::path moved;
    fs::path replacement;
    HRESULT result = E_PENDING;
    bool replaced = false;
    bool recycled = false;
    bool recycled_expected_contents = false;

    IFACEMETHODIMP PreDeleteItem(DWORD flags, IShellItem*) override {
        if (!(flags & TSF_DELETE_RECYCLE_IF_POSSIBLE)) return E_ABORT;
        if (scenario != Case::ReplaceLeaf && scenario != Case::RedirectParent) return S_OK;
        const fs::path original = scenario == Case::ReplaceLeaf ? source : source.parent_path();
        if (!MoveFileW(original.c_str(), moved.c_str())) {
            return HRESULT_FROM_WIN32(GetLastError());
        }
        if (!MoveFileW(replacement.c_str(), original.c_str())) {
            return HRESULT_FROM_WIN32(GetLastError());
        }
        replaced = true;
        return S_OK;
    }

    IFACEMETHODIMP PostDeleteItem(DWORD, IShellItem*, HRESULT status, IShellItem* new_item) override {
        result = status;
        recycled = new_item != nullptr && SUCCEEDED(status);
        if (recycled) {
            PWSTR path = nullptr;
            if (SUCCEEDED(new_item->GetDisplayName(SIGDN_FILESYSPATH, &path)) && path) {
                const char* expected = scenario == Case::RedirectParent ? "outside sentinel" :
                    scenario == Case::ReplaceLeaf ? "replacement" : "reviewed";
                recycled_expected_contents = HasText(path, expected);
            }
            CoTaskMemFree(path);
        }
        return S_OK;
    }

    IFACEMETHODIMP StartOperations() override { return S_OK; }
    IFACEMETHODIMP FinishOperations(HRESULT) override { return S_OK; }
    IFACEMETHODIMP PreRenameItem(DWORD, IShellItem*, LPCWSTR) override { return E_ABORT; }
    IFACEMETHODIMP PostRenameItem(DWORD, IShellItem*, LPCWSTR, HRESULT, IShellItem*) override { return S_OK; }
    IFACEMETHODIMP PreMoveItem(DWORD, IShellItem*, IShellItem*, LPCWSTR) override { return E_ABORT; }
    IFACEMETHODIMP PostMoveItem(DWORD, IShellItem*, IShellItem*, LPCWSTR, HRESULT, IShellItem*) override { return S_OK; }
    IFACEMETHODIMP PreCopyItem(DWORD, IShellItem*, IShellItem*, LPCWSTR) override { return E_ABORT; }
    IFACEMETHODIMP PostCopyItem(DWORD, IShellItem*, IShellItem*, LPCWSTR, HRESULT, IShellItem*) override { return S_OK; }
    IFACEMETHODIMP PreNewItem(DWORD, IShellItem*, LPCWSTR) override { return E_ABORT; }
    IFACEMETHODIMP PostNewItem(DWORD, IShellItem*, LPCWSTR, LPCWSTR, DWORD, HRESULT, IShellItem*) override { return S_OK; }
    IFACEMETHODIMP UpdateProgress(UINT, UINT) override { return S_OK; }
    IFACEMETHODIMP ResetTimer() override { return S_OK; }
    IFACEMETHODIMP PauseTimer() override { return S_OK; }
    IFACEMETHODIMP ResumeTimer() override { return S_OK; }
};

void Check(HRESULT status, const char* operation) {
    if (SUCCEEDED(status)) return;
    std::cerr << operation << " HRESULT=0x" << std::hex << status << '\n';
    throw std::runtime_error(operation);
}

void Write(const fs::path& path, const char* contents) {
    std::ofstream file;
    file.exceptions(std::ios::failbit | std::ios::badbit);
    file.open(path, std::ios::binary);
    file << contents;
    file.close();
}

bool HasText(const fs::path& path, const char* expected) {
    std::ifstream file(path, std::ios::binary);
    std::string contents;
    std::getline(file, contents);
    return contents == expected;
}

void Run(const fs::path& fixture, const wchar_t* label, Case scenario) {
    const fs::path root = fixture / label;
    const fs::path parent = root / L"parent";
    fs::create_directories(parent);
    auto probe = Make<Probe>();
    probe->scenario = scenario;
    probe->source = parent / L"file.txt";
    probe->moved = root / L"original";
    probe->replacement = root / L"replacement";
    Write(probe->source, "reviewed");
    if (scenario == Case::ReplaceLeaf) Write(probe->replacement, "replacement");
    const fs::path outside = root / L"outside";
    if (scenario == Case::RedirectParent) {
        fs::create_directory(outside);
        Write(outside / L"file.txt", "outside sentinel");
        if (!CreateSymbolicLinkW(probe->replacement.c_str(), outside.c_str(),
            SYMBOLIC_LINK_FLAG_DIRECTORY | SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE)) {
            throw std::runtime_error("directory symlink creation failed");
        }
    }

    ComPtr<IShellItem> item;
    Check(SHCreateItemFromParsingName(probe->source.c_str(), nullptr, IID_PPV_ARGS(&item)),
        "SHCreateItemFromParsingName");
    ComPtr<IFileOperation> operation;
    Check(CoCreateInstance(CLSID_FileOperation, nullptr, CLSCTX_INPROC_SERVER,
        IID_PPV_ARGS(&operation)), "CoCreateInstance");
    Check(operation->SetOperationFlags(FOFX_RECYCLEONDELETE | FOF_WANTNUKEWARNING |
        FOF_NO_CONNECTED_ELEMENTS | FOF_NOERRORUI | FOFX_EARLYFAILURE | FOF_SILENT),
        "SetOperationFlags");
    Check(operation->DeleteItem(item.Get(), probe.Get()), "DeleteItem");

    HANDLE guard = INVALID_HANDLE_VALUE;
    if (scenario == Case::DenyDelete) {
        guard = CreateFileW(probe->source.c_str(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE,
            nullptr, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, nullptr);
        if (guard == INVALID_HANDLE_VALUE) throw std::runtime_error("guard open failed");
    }
    const HRESULT performed = operation->PerformOperations();
    if (guard != INVALID_HANDLE_VALUE) CloseHandle(guard);

    BOOL aborted = FALSE;
    Check(operation->GetAnyOperationsAborted(&aborted), "GetAnyOperationsAborted");
    const fs::path original = scenario == Case::ReplaceLeaf ? probe->moved : probe->moved / L"file.txt";
    std::wcout << std::boolalpha << label << L" perform=0x" << std::hex << performed
        << L" post=0x" << probe->result << L" aborted=" << (aborted != FALSE)
        << L" recycle-item=" << probe->recycled
        << L" recycle-item-has-expected-contents=" << probe->recycled_expected_contents
        << L" swapped=" << probe->replaced
        << L" requested-path-present=" << fs::exists(probe->source)
        << L" reviewed-at-requested-path=" << HasText(probe->source, "reviewed")
        << L" reviewed-at-moved-path=" << HasText(original, "reviewed")
        << L" outside-sentinel-present=" << HasText(outside / L"file.txt", "outside sentinel")
        << std::endl;
}

int main() {
    try {
        Check(CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED), "CoInitializeEx");
        const fs::path temp = fs::absolute(fs::temp_directory_path()).lexically_normal();
        for (fs::path part = temp; !part.empty(); part = part.parent_path()) {
            const DWORD attributes = GetFileAttributesW(part.c_str());
            if (attributes == INVALID_FILE_ATTRIBUTES || (attributes & FILE_ATTRIBUTE_REPARSE_POINT)) {
                throw std::runtime_error("temp path unavailable or reparsed");
            }
            if (part == part.parent_path()) break;
        }
        GUID id{};
        Check(CoCreateGuid(&id), "CoCreateGuid");
        wchar_t name[39]{};
        if (!StringFromGUID2(id, name, 39)) throw std::runtime_error("fixture name failed");
        const fs::path fixture = temp / (std::wstring(L"getcontext-recycle-") + name);
        if (!fs::create_directory(fixture)) throw std::runtime_error("fixture already exists");
        std::wcout << L"Fixture retained at " << fixture << std::endl;
        Run(fixture, L"baseline", Case::Baseline);
        Run(fixture, L"deny-delete", Case::DenyDelete);
        Run(fixture, L"replace-leaf", Case::ReplaceLeaf);
        Run(fixture, L"redirect-parent", Case::RedirectParent);
        CoUninitialize();
        return 0;
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
