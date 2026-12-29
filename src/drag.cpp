// Built with the Windows SDK on the Windows runner.
#define NOMINMAX
#define UNICODE
#include <windows.h>
#include <shlobj.h>
#include <shlwapi.h>
#include <exdisp.h>
#include <uiautomation.h>
#include <wrl.h>
#include <algorithm>
#include <memory>
#include <string>
#include <vector>
#include <atomic>
using namespace Microsoft::WRL;
using std::wstring;
using std::vector;
using u64 = unsigned long long;
extern "C" int desk_read(void *,int,u64,void *);
extern "C" void desk_end(void *,int);

static wstring display(IShellItem *item,SIGDN kind) {
    PWSTR value=nullptr;
    if (FAILED(item->GetDisplayName(kind,&value))) return {};
    wstring result(value);
    CoTaskMemFree(value);
    return result;
}
static void emitPath(const wstring &path,void *data,void (*add)(void *,const char *)) {
    if (path.empty() || path.rfind(L"\\\\",0)==0) return;
    vector<char> bytes(path.size()*4+1);
    if (WideCharToMultiByte(CP_UTF8,WC_ERR_INVALID_CHARS,path.c_str(),-1,bytes.data(),int(bytes.size()),nullptr,nullptr))
        add(data,bytes.data());
}
static ComPtr<IShellView> activeView(HWND root,bool desktop) {
    ComPtr<IShellWindows> windows;
    if (FAILED(CoCreateInstance(CLSID_ShellWindows,nullptr,CLSCTX_ALL,IID_PPV_ARGS(&windows)))) return {};
    long count=0;
    windows->get_Count(&count);
    ComPtr<IShellView> found;
    for(long i=0;i<(desktop?1:count);i++) {
        VARIANT index{},empty{};
        index.vt=VT_I4; index.lVal=desktop?CSIDL_DESKTOP:i;
        ComPtr<IDispatch> dispatch;
        long hwnd=0;
        if (desktop) windows->FindWindowSW(&index,&empty,SWC_DESKTOP,&hwnd,SWFO_NEEDDISPATCH,&dispatch);
        else windows->Item(index,&dispatch);
        if (!dispatch) continue;
        ComPtr<IServiceProvider> provider;
        ComPtr<IShellBrowser> browser;
        ComPtr<IShellView> view;
        HWND h=nullptr;
        if (FAILED(dispatch.As(&provider)) || FAILED(provider->QueryService(SID_STopLevelBrowser,IID_PPV_ARGS(&browser))) ||
            FAILED(browser->QueryActiveShellView(&view)) || FAILED(view->GetWindow(&h)) ||
            !IsWindowVisible(h) || GetAncestor(h,GA_ROOT)!=root) continue;
        if (found && found.Get()!=view.Get()) return {};
        found=view;
    }
    return found;
}
static void hit(POINT pt,bool folder,void *data,void (*add)(void *,const char *)) {
    HWND window=WindowFromPoint(pt), root=GetAncestor(window,GA_ROOT);
    wchar_t cls[128]={};
    GetClassName(root,cls,128);
    bool desktop=wcscmp(cls,L"Progman")==0 || wcscmp(cls,L"WorkerW")==0;
    if (!desktop && wcscmp(cls,L"CabinetWClass")) return;
    auto shell=activeView(root,desktop);
    HWND pane=nullptr;
    ComPtr<IFolderView2> view;
    if (!shell || FAILED(shell.As(&view)) || FAILED(shell->GetWindow(&pane)) ||
        (pane!=window && !IsChild(pane,window))) return;
    ComPtr<IUIAutomation> automation;
    ComPtr<IUIAutomationElement> element;
    ComPtr<IUIAutomationTreeWalker> walker;
    if (FAILED(CoCreateInstance(__uuidof(CUIAutomation),nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&automation))) ||
        FAILED(automation->ElementFromPoint(pt,&element)) || FAILED(automation->get_ControlViewWalker(&walker))) return;
    CONTROLTYPEID type=0;
    for(int i=0;i<8 && element;i++) {
        if (FAILED(element->get_CurrentControlType(&type))) return;
        if (type==UIA_ListItemControlTypeId || type==UIA_DataItemControlTypeId ||
            type==UIA_ListControlTypeId || type==UIA_DataGridControlTypeId) break;
        ComPtr<IUIAutomationElement> parent;
        walker->GetParentElement(element.Get(),&parent);
        element=parent;
    }
    if (!element) return;
    if (type==UIA_ListControlTypeId || type==UIA_DataGridControlTypeId) {
        if (!folder) return;
        if (desktop) {
            PWSTR dir=nullptr;
            if (SUCCEEDED(SHGetKnownFolderPath(FOLDERID_Desktop,0,nullptr,&dir))) {
                emitPath(dir,data,add); CoTaskMemFree(dir);
            }
        } else {
            ComPtr<IPersistFolder2> persist;
            PIDLIST_ABSOLUTE pidl=nullptr;
            if (FAILED(view->GetFolder(IID_PPV_ARGS(&persist))) || FAILED(persist->GetCurFolder(&pidl))) return;
            ComPtr<IShellItem> item;
            if (SUCCEEDED(SHCreateItemFromIDList(pidl,IID_PPV_ARGS(&item)))) emitPath(display(item.Get(),SIGDN_FILESYSPATH),data,add);
            CoTaskMemFree(pidl);
        }
        return;
    }
    if (type!=UIA_ListItemControlTypeId && type!=UIA_DataItemControlTypeId) return;
    BSTR name=nullptr;
    if (FAILED(element->get_CurrentName(&name)) || !name) return;
    wstring label(name),path;
    SysFreeString(name);
    int count=0;
    if (FAILED(view->ItemCount(SVGIO_ALLVIEW,&count)) || count>10000) return;
    for(int i=0;i<count;i++){
        ComPtr<IShellItem> item;
        if (FAILED(view->GetItem(i,IID_PPV_ARGS(&item)))) return;
        if (display(item.Get(),SIGDN_NORMALDISPLAY)==label){
            if (!path.empty()) return;
            path=display(item.Get(),SIGDN_FILESYSPATH);
            if (path.empty()) return;
        }
    }
    if (path.empty()) return;
    ComPtr<IShellItemArray> selection;
    DWORD n=0;
    if (!folder && SUCCEEDED(view->GetSelection(FALSE,&selection)) && selection &&
        SUCCEEDED(selection->GetCount(&n)) && n>1) {
        if (n>64) return;
        vector<wstring> paths;
        for(DWORD i=0;i<n;i++){
            ComPtr<IShellItem> item;
            if (FAILED(selection->GetItemAt(i,&item))) return;
            auto p=display(item.Get(),SIGDN_FILESYSPATH);
            if (p.empty() || p.rfind(L"\\\\",0)==0) return;
            paths.push_back(p);
        }
        if (std::find(paths.begin(),paths.end(),path)!=paths.end()) {
            for(auto &p:paths) emitPath(p,data,add);
            return;
        }
    }
    emitPath(path,data,add);
}
extern "C" void desk_probe(int x,int y,int folder,void *data,void (*add)(void *,const char *)){
    if (FAILED(CoInitializeEx(nullptr,COINIT_MULTITHREADED))) return;
    hit({x,y},folder!=0,data,add);
    CoUninitialize();
}

struct Batch {
    void *data;
    vector<FILEDESCRIPTORW> descriptors;
    std::atomic<bool> failed{false},dropped{false};
    ~Batch(){desk_end(data,dropped && !failed);}
};
struct Stream final : public IStream {
    std::atomic<ULONG> refs{1};
    ULONG STDMETHODCALLTYPE AddRef() override {return ++refs;}
    ULONG STDMETHODCALLTYPE Release() override {
        ULONG n=--refs;
        if(!n)delete this;
        return n;
    }
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID id,void **out) override {
        if(!out)return E_POINTER;
        *out=nullptr;
        if(id==IID_IUnknown || id==IID_IStream)*out=static_cast<IStream*>(this);
        else if(id==IID_ISequentialStream)*out=static_cast<ISequentialStream*>(this);
        else return E_NOINTERFACE;
        AddRef();
        return S_OK;
    }
    std::shared_ptr<Batch> batch;
    int index=0;
    u64 size=0,pos=0,base=0;
    vector<unsigned char> cache;
    bool started=false;
    HRESULT STDMETHODCALLTYPE Read(void *out,ULONG count,ULONG *read) override {
        ULONG total=0;
        if(read)*read=0;
        while(total<count && (pos<size || !started)){
            if(!started || pos<base || pos>=base+cache.size()){
                cache.resize(1<<20); base=pos;
                int n=desk_read(batch->data,index,pos,cache.data());
                if(n<0){batch->failed=true;return STG_E_READFAULT;}
                cache.resize(n);started=true;
                if(!n) break;
            }
            ULONG n=ULONG(std::min<u64>(count-total,base+cache.size()-pos));
            memcpy(static_cast<BYTE*>(out)+total,cache.data()+pos-base,n);
            pos+=n;total+=n;
        }
        if(read)*read=total;
        return total==count?S_OK:S_FALSE;
    }
    HRESULT STDMETHODCALLTYPE Seek(LARGE_INTEGER move,DWORD from,ULARGE_INTEGER *result) override{
        if(from>STREAM_SEEK_END)return STG_E_INVALIDFUNCTION;
        auto p=(from==STREAM_SEEK_SET?0:from==STREAM_SEEK_CUR?pos:size)+move.QuadPart;
        if(p>size)return STG_E_INVALIDFUNCTION;
        pos=p;if(result)result->QuadPart=p;return S_OK;
    }
    HRESULT STDMETHODCALLTYPE Stat(STATSTG *s,DWORD) override{*s={};s->type=STGTY_STREAM;s->cbSize.QuadPart=size;return S_OK;}
    HRESULT STDMETHODCALLTYPE Write(const void*,ULONG,ULONG*) override{return STG_E_ACCESSDENIED;}
    HRESULT STDMETHODCALLTYPE SetSize(ULARGE_INTEGER) override{return STG_E_ACCESSDENIED;}
    HRESULT STDMETHODCALLTYPE CopyTo(IStream *out,ULARGE_INTEGER count,ULARGE_INTEGER *read,ULARGE_INTEGER *written) override{
        if(!out)return E_POINTER;
        if(read)read->QuadPart=0;
        if(written)written->QuadPart=0;
        vector<BYTE> bytes(65536);
        while(count.QuadPart){
            ULONG n=0,w=0;
            HRESULT result=Read(bytes.data(),ULONG(std::min<u64>(bytes.size(),count.QuadPart)),&n);
            if(FAILED(result))return result;
            if(!n)return S_FALSE;
            if(read)read->QuadPart+=n;
            result=out->Write(bytes.data(),n,&w);
            if(written)written->QuadPart+=w;
            if(FAILED(result))return result;
            if(n!=w)return STG_E_MEDIUMFULL;
            count.QuadPart-=n;
        }
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE Commit(DWORD) override{return E_NOTIMPL;}
    HRESULT STDMETHODCALLTYPE Revert() override{return E_NOTIMPL;}
    HRESULT STDMETHODCALLTYPE LockRegion(ULARGE_INTEGER,ULARGE_INTEGER,DWORD) override{return E_NOTIMPL;}
    HRESULT STDMETHODCALLTYPE UnlockRegion(ULARGE_INTEGER,ULARGE_INTEGER,DWORD) override{return E_NOTIMPL;}
    HRESULT STDMETHODCALLTYPE Clone(IStream**) override{return E_NOTIMPL;}
};
struct Files final : public IDataObject,public IDropSource {
    std::atomic<ULONG> refs{1};
    ULONG STDMETHODCALLTYPE AddRef() override {return ++refs;}
    ULONG STDMETHODCALLTYPE Release() override {
        ULONG n=--refs;
        if(!n)delete this;
        return n;
    }
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID id,void **out) override {
        if(!out)return E_POINTER;
        *out=nullptr;
        if(id==IID_IUnknown || id==IID_IDataObject)*out=static_cast<IDataObject*>(this);
        else if(id==IID_IDropSource)*out=static_cast<IDropSource*>(this);
        else return E_NOINTERFACE;
        AddRef();
        return S_OK;
    }
    std::shared_ptr<Batch> batch;
    FORMATETC formats[2]={
        {CLIPFORMAT(RegisterClipboardFormatW(CFSTR_FILEDESCRIPTORW)),nullptr,DVASPECT_CONTENT,-1,TYMED_HGLOBAL},
        {CLIPFORMAT(RegisterClipboardFormatW(CFSTR_FILECONTENTS)),nullptr,DVASPECT_CONTENT,0,TYMED_ISTREAM}};
    HRESULT STDMETHODCALLTYPE QueryContinueDrag(BOOL escape,DWORD keys) override{
        return escape?DRAGDROP_S_CANCEL:(keys&MK_LBUTTON)?S_OK:DRAGDROP_S_DROP;
    }
    HRESULT STDMETHODCALLTYPE GiveFeedback(DWORD) override{return DRAGDROP_S_USEDEFAULTCURSORS;}
    HRESULT STDMETHODCALLTYPE QueryGetData(FORMATETC *f) override{
        for(auto &fmt:formats)if(f->cfFormat==fmt.cfFormat && (f->tymed&fmt.tymed))return S_OK;
        return DV_E_FORMATETC;
    }
    HRESULT STDMETHODCALLTYPE GetData(FORMATETC *f,STGMEDIUM *medium) override{
        if(FAILED(QueryGetData(f)))return DV_E_FORMATETC;
        *medium={};
        auto &items=batch->descriptors;
        if(f->cfFormat==formats[0].cfFormat){
            auto bytes=items.size()*sizeof(FILEDESCRIPTORW);
            auto h=GlobalAlloc(GHND,offsetof(FILEGROUPDESCRIPTORW,fgd)+bytes);
            if(!h)return E_OUTOFMEMORY;
            auto group=static_cast<FILEGROUPDESCRIPTORW*>(GlobalLock(h));
            if(!group){GlobalFree(h);return E_OUTOFMEMORY;}
            group->cItems=UINT(items.size());memcpy(group->fgd,items.data(),bytes);
            GlobalUnlock(h);medium->tymed=TYMED_HGLOBAL;medium->hGlobal=h;
        }else{
            if(f->lindex<0 || size_t(f->lindex)>=items.size())return DV_E_LINDEX;
            ComPtr<Stream> stream;stream.Attach(new Stream());
            stream.Get()->batch=batch;stream.Get()->index=f->lindex;
            auto &item=items[f->lindex];
            stream.Get()->size=(u64(item.nFileSizeHigh)<<32)|item.nFileSizeLow;
            if(!stream.Get()->size){BYTE b;if(FAILED(stream.Get()->Read(&b,1,nullptr)))return STG_E_READFAULT;}
            medium->tymed=TYMED_ISTREAM;medium->pstm=stream.Detach();
        }
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE EnumFormatEtc(DWORD dir,IEnumFORMATETC **out) override{return dir==DATADIR_GET?SHCreateStdEnumFmtEtc(2,formats,out):E_NOTIMPL;}
    HRESULT STDMETHODCALLTYPE GetDataHere(FORMATETC*,STGMEDIUM*) override{return E_NOTIMPL;}
    HRESULT STDMETHODCALLTYPE GetCanonicalFormatEtc(FORMATETC*,FORMATETC*) override{return E_NOTIMPL;}
    HRESULT STDMETHODCALLTYPE SetData(FORMATETC*,STGMEDIUM*,BOOL) override{return E_NOTIMPL;}
    HRESULT STDMETHODCALLTYPE DAdvise(FORMATETC*,DWORD,IAdviseSink*,DWORD*) override{return OLE_E_ADVISENOTSUPPORTED;}
    HRESULT STDMETHODCALLTYPE DUnadvise(DWORD) override{return OLE_E_ADVISENOTSUPPORTED;}
    HRESULT STDMETHODCALLTYPE EnumDAdvise(IEnumSTATDATA**) override{return OLE_E_ADVISENOTSUPPORTED;}
};
extern "C" void desk_drag(void *data,int n,const char **names,const u64 *sizes){
    auto batch=std::make_shared<Batch>();batch->data=data;
    if(!(GetAsyncKeyState(VK_LBUTTON)&0x8000) || FAILED(OleInitialize(nullptr)))return;
    ComPtr<Files> files;files.Attach(new Files());files.Get()->batch=batch;
    for(int i=0;i<n;i++){
        FILEDESCRIPTORW item{};
        item.dwFlags=FD_FILESIZE|FD_ATTRIBUTES|FD_PROGRESSUI;
        item.dwFileAttributes=FILE_ATTRIBUTE_NORMAL;
        item.nFileSizeLow=DWORD(sizes[i]);item.nFileSizeHigh=DWORD(sizes[i]>>32);
        MultiByteToWideChar(CP_UTF8,0,names[i],-1,item.cFileName,MAX_PATH);
        batch->descriptors.push_back(item);
    }
    DWORD effect=0;
    batch->dropped=DoDragDrop(files.Get(),files.Get(),DROPEFFECT_COPY,&effect)==DRAGDROP_S_DROP && effect==DROPEFFECT_COPY;
    files.Reset();OleUninitialize();
}
