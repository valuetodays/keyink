using System;
using System.Runtime.InteropServices;

public static class ProbeCheck {
    // Only the disposable child host installs a checkpoint.
    public static Action PendingCheckpoint { get; set; }

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int CanUnload();
    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int GetClass(ref Guid clsid, ref Guid iid, IntPtr output);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int Query(IntPtr self, ref Guid iid, out IntPtr result);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate uint Count(IntPtr self);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int Create(IntPtr self, IntPtr outer, ref Guid iid, out IntPtr result);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int ServerLock(IntPtr self, int acquire);

    private static T Slot<T>(IntPtr self, int index) where T : Delegate {
        IntPtr table = Marshal.ReadIntPtr(self);
        return Marshal.GetDelegateForFunctionPointer<T>(Marshal.ReadIntPtr(table, index * IntPtr.Size));
    }

    private static void Check(bool ok, string message) {
        if (!ok) {
            throw new InvalidOperationException(message);
        }
    }

    private static uint Release(IntPtr obj) {
        return Slot<Count>(obj, 2)(obj);
    }

    private static IntPtr Factory(GetClass get, Guid iid, Guid clsid) {
        IntPtr output = Marshal.AllocHGlobal(IntPtr.Size);
        try {
            Marshal.WriteIntPtr(output, new IntPtr(1));
            int hr = get(ref clsid, ref iid, output);
            IntPtr result = Marshal.ReadIntPtr(output);
            if (iid == Guid.Empty) {
                Check(hr == unchecked((int)0x80004002) && result == IntPtr.Zero, "unsupported factory IID");
            } else {
                Check(hr == 0 && result != IntPtr.Zero, "get factory");
            }
            return result;
        } finally {
            Marshal.FreeHGlobal(output);
        }
    }

    private static void Exercise(GetClass get, CanUnload unload, Guid clsid) {
        const int NoInterface = unchecked((int)0x80004002);
        Guid unknown = new Guid("00000000-0000-0000-C000-000000000046");
        Guid factoryId = new Guid("00000001-0000-0000-C000-000000000046");
        Guid unsupported = Guid.Empty;
        Factory(get, unsupported, clsid);
        Check(unload() == 0, "failed lookup leaked");

        IntPtr f = Factory(get, unknown, clsid);
        Check(unload() == 1, "factory must pin DLL");
        var query = Slot<Query>(f, 0);
        Check(query(f, ref factoryId, out IntPtr cf) == 0 && cf == f, "factory identity");
        Check(Release(cf) == 1, "factory QI reference");
        Check(query(f, ref unsupported, out IntPtr bad) == NoInterface && bad == IntPtr.Zero, "bad QI");
        var create = Slot<Create>(f, 3);
        Check(create(f, f, ref unknown, out bad) == unchecked((int)0x80040110) && bad == IntPtr.Zero, "aggregation");
        Check(create(f, IntPtr.Zero, ref factoryId, out bad) == NoInterface && bad == IntPtr.Zero, "invalid instance IID");
        Check(create(f, IntPtr.Zero, ref unknown, out IntPtr a) == 0 && a != IntPtr.Zero, "first instance");
        Check(create(f, IntPtr.Zero, ref unknown, out IntPtr b) == 0 && b != IntPtr.Zero && a != b, "independent instances");
        Check(Release(f) == 0 && unload() == 1, "instances outlive factory");
        Check(Slot<Query>(a, 0)(a, ref unknown, out IntPtr alias) == 0 && alias == a, "IUnknown identity");
        Check(Slot<Query>(a, 0)(a, ref factoryId, out bad) == NoInterface && bad == IntPtr.Zero, "instance is not factory");
        Check(Slot<Count>(a, 1)(a) == 3 && Release(alias) == 2 && Release(a) == 1, "balanced references");
        Check(Release(b) == 0 && unload() == 1, "last object retained");
        Check(Release(a) == 0 && unload() == 0, "last object released");

        f = Factory(get, factoryId, clsid);
        var serverLock = Slot<ServerLock>(f, 4);
        Check(serverLock(f, 1) == 0 && serverLock(f, 1) == 0, "nested locks");
        Check(Release(f) == 0 && unload() == 1, "lock outlives factory");
        f = Factory(get, factoryId, clsid);
        Check(serverLock(f, 0) == 0 && Release(f) == 0 && unload() == 1, "one lock remains");
        f = Factory(get, factoryId, clsid);
        Check(serverLock(f, 0) == 0 && unload() == 1, "factory still live");
        Check(serverLock(f, 0) == unchecked((int)0x8000FFFF), "lock underflow");
        Check(Release(f) == 0 && unload() == 0, "final unlock");
    }

    [DllImport("ole32.dll")]
    private static extern int CoCreateInstance(ref Guid clsid, IntPtr outer, uint context,
        ref Guid iid, out IntPtr result);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int Activate(IntPtr self, IntPtr manager, uint client);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int Deactivate(IntPtr self);

    // Explicit test double for the first two ITfKeystrokeMgr slots. Actual
    // Windows integration runs after machine registration in registration.cpp.
    [ComVisible(true), Guid("AA80E7F0-2021-11D2-93E0-0060B067B86E")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface KeyManager {
        [PreserveSig] int Advise(uint client, IntPtr sink, int foreground);
        [PreserveSig] int Unadvise(uint client);
    }

    // Prefixes of the SDK vtables. Unused slots must never be invoked.
    [ComVisible(true), Guid("AA80E801-2021-11D2-93E0-0060B067B86E")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface ThreadApi {
        [PreserveSig] int T1();
        [PreserveSig] int T2();
        [PreserveSig] int T3();
        [PreserveSig] int T4();
        [PreserveSig] int GetFocus(out IntPtr doc);
    }

    [ComVisible(true), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface DocumentApi {
        [PreserveSig] int D1();
        [PreserveSig] int D2();
        [PreserveSig] int D3();
        [PreserveSig] int GetTop(out IntPtr context);
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct StatusPair { public uint Dynamic, Fixed; }

    [ComVisible(true), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface ContextApi {
        [PreserveSig] int Request(uint client, IntPtr edit, uint flags, out int result);
        [PreserveSig] int C2();
        [PreserveSig] int Selection(uint cookie, uint index, uint count, IntPtr selection, out uint fetched);
        [PreserveSig] int C4();
        [PreserveSig] int C5();
        [PreserveSig] int C6();
        [PreserveSig] int GetActiveView(out IntPtr view);
        [PreserveSig] int C8();
        [PreserveSig] int GetStatus(out StatusPair flags);
        [PreserveSig] int C10();
        [PreserveSig] int Property(ref Guid type, out IntPtr property);
    }

    [ComVisible(true), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface PropertyApi {
        [PreserveSig] int P1();
        [PreserveSig] int P2();
        [PreserveSig] int GetValue(uint cookie, IntPtr range, IntPtr variant);
    }

    [ComVisible(true), Guid("FDE1EAEE-6924-4CDF-91E7-DA38CFF5559D")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface ScopeApi {
        [PreserveSig] int Scopes(out IntPtr values, out uint count);
    }

    [ComVisible(true), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface ViewApi {
        [PreserveSig] int V1();
        [PreserveSig] int Extent(uint cookie, IntPtr range, out Box rect, out int clipped);
        [PreserveSig] int V3();
        [PreserveSig] int WindowHandle(out IntPtr handle);
    }

    [ComVisible(true), Guid("55CE16BA-3014-41C1-9CEB-FADE1446AC6C")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface InsertApi {
        [PreserveSig] int Insert(uint cookie, uint flags, IntPtr text, int length, IntPtr range);
    }

    [ComVisible(true), ClassInterface(ClassInterfaceType.None)]
    public sealed class Context : ContextApi, PropertyApi, ScopeApi, ViewApi, InsertApi {
        public IntPtr Window;
        public string Written = "";
        public bool Reject, Restrict, QueueWrite, RefuseQueue;
        public void CompleteWrite() {
            var callback = Slot<ReadSession>(Retained, 3);
            try {
                Check(callback(Retained, 124) == 0, "deferred callback");
                Check(callback(Retained, 124) < 0, "duplicate callback");
            } finally {
                Marshal.Release(Retained);
                Retained = IntPtr.Zero;
            }
        }
        public int Writes;
        public int V1() => -1;
        public bool Missing, Clipped;
        public int Offset, Extents;
        public IntPtr VisiblePanel;
        public Action DuringExtent;
        public int Extent(uint cookie, IntPtr range, out Box rect, out int clipped) {
            Extents++;
            rect = new Box { Left = 64 + Offset, Right = 64 + Offset, Top = 64, Bottom = 84 };
            clipped = Clipped ? 1 : 0;
            DuringExtent?.Invoke();
            if (cookie != 123 || range == IntPtr.Zero || Missing) {
                return unchecked((int)0x80040206);
            }
            return 0;
        }
        public int V3() => -1;
        public int WindowHandle(out IntPtr handle) {
            handle = Window;
            return 0;
        }
        public Action AfterInsert;
        public int Insert(uint cookie, uint flags, IntPtr text, int length, IntPtr range) {
            long insertStart = recording == null ? 0 : Clock();
            Writes++;
            if (cookie != 124 || flags != 1 || range != IntPtr.Zero || Reject) {
                return -1;
            }
            var value = Marshal.PtrToStringUni(text, length);
            // EM_REPLACESEL targets only the hidden test-owned Edit.
            IntPtr buffer = Marshal.StringToHGlobalUni(value);
            try {
                SendMessageW(Window, 0x00C2, IntPtr.Zero, buffer);
            } finally {
                Marshal.FreeHGlobal(buffer);
            }
            Written += value;
            AfterInsert?.Invoke();
            if (recording != null) {
                recording[10] = Clock() - insertStart;
            }
            return 0;
        }
        [UnmanagedFunctionPointer(CallingConvention.StdCall)]
        private delegate int ReadSession(IntPtr self, uint cookie);
        public int[] Types = new int[] { 57 };
        public int Requests, Reads;
        public bool Denied;
        public Action DuringRead;
        public IntPtr Retained;
        public void CheckLate() {
            try {
                Check(Slot<ReadSession>(Retained, 3)(Retained, 123) < 0, "late callback");
            } finally {
                Marshal.Release(Retained);
                Retained = IntPtr.Zero;
            }
        }
        public int Request(uint client, IntPtr edit, uint flags, out int result) {
            Requests++;
            result = -1;
            if (Denied) {
                Marshal.AddRef(edit);
                Retained = edit;
                return -1;
            }
            if (flags == 6 && QueueWrite && client == 42) {
                Check(Retained == IntPtr.Zero, "one pending write");
                Marshal.AddRef(edit);
                Retained = edit;
                result = 0x40300;
                return RefuseQueue ? -1 : 0;
            }
            if (client != 42 || (flags != 3 && flags != 7 && flags != 6)) {
                return -1;
            }
            if (flags != 3 && Restrict) {
                Types = new int[] { 31 };
            }
            result = Slot<ReadSession>(edit, 3)(edit, flags != 3 ? 124u : 123u);
            return 0;
        }
        public int Selection(uint cookie, uint index, uint count, IntPtr selection, out uint fetched) {
            fetched = 0;
            if ((cookie != 123 && cookie != 124) || index != uint.MaxValue || count != 1) {
                return -1;
            }
            Marshal.WriteIntPtr(selection, Marshal.GetIUnknownForObject(this));
            fetched = 1;
            return 0;
        }
        public int C10() => -1;
        public int Property(ref Guid type, out IntPtr property) {
            property = IntPtr.Zero;
            if (type != new Guid("1713DD5A-68E7-4A5B-9AF6-592A595C778D")) {
                return -1;
            }
            property = Marshal.GetComInterfaceForObject(this, typeof(PropertyApi));
            return 0;
        }
        public int P1() => -1;
        public int P2() => -1;
        public int GetValue(uint cookie, IntPtr range, IntPtr variant) {
            if ((cookie != 123 && cookie != 124) || range == IntPtr.Zero) {
                return -1;
            }
            Marshal.WriteInt16(variant, 13);
            Marshal.WriteIntPtr(variant, 8, Marshal.GetIUnknownForObject(this));
            return 0;
        }
        public int Scopes(out IntPtr values, out uint count) {
            Reads++;
            DuringRead?.Invoke();
            count = (uint)Types.Length;
            values = Marshal.AllocCoTaskMem(Types.Length * 4);
            Marshal.Copy(Types, 0, values, Types.Length);
            return 0;
        }
        public int StatusCalls, ViewCalls, Result;
        public long Flags;
        public int C2() => -1;
        public int C4() => -1;
        public int C5() => -1;
        public int C6() => -1;
        public int C8() => -1;
        public int GetActiveView(out IntPtr view) {
            ViewCalls++;
            if (Window != IntPtr.Zero) {
                view = Marshal.GetComInterfaceForObject(this, typeof(ViewApi));
                return 0;
            }
            view = IntPtr.Zero;
            return -1;
        }
        public int GetStatus(out StatusPair flags) {
            StatusCalls++;
            flags = new StatusPair { Dynamic = (uint)Flags };
            return Result;
        }
    }

    [ComVisible(true), ClassInterface(ClassInterfaceType.None)]
    public sealed class Manager : KeyManager, ThreadApi, DocumentApi {
        public Context Top;
        public int T1() => -1;
        public int T2() => -1;
        public int T3() => -1;
        public int T4() => -1;
        public int D1() => -1;
        public int D2() => -1;
        public int D3() => -1;
        public int GetFocus(out IntPtr doc) {
            doc = Marshal.GetComInterfaceForObject(this, typeof(DocumentApi));
            return 0;
        }
        public int GetTop(out IntPtr context) {
            context = Top == null ? IntPtr.Zero : Marshal.GetComInterfaceForObject(Top, typeof(ContextApi));
            return 0;
        }
        public IntPtr Current;
        public uint Owner;
        public int Count;
        public bool FailOnce;
        public int Advise(uint client, IntPtr sink, int foreground) {
            if (client != 42 || sink == IntPtr.Zero || foreground != 1 || Current != IntPtr.Zero) {
                return unchecked((int)0x80070057);
            }
            Marshal.AddRef(sink);
            Current = sink;
            Owner = client;
            ++Count;
            return 0;
        }
        public int Unadvise(uint client) {
            if (client != Owner || Current == IntPtr.Zero) {
                return unchecked((int)0x80040200);
            }
            if (FailOnce) {
                FailOnce = false;
                return unchecked((int)0x80004005);
            }
            Marshal.Release(Current);
            Current = IntPtr.Zero;
            return 0;
        }
    }

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int KeyCall(IntPtr self, IntPtr context, UIntPtr key, IntPtr flags, out int eaten);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int FocusCall(IntPtr self, int foreground);

    private static void CheckAccess(Manager manager) {
        var ctx = new Context();
        var ptr = Marshal.GetComInterfaceForObject(ctx, typeof(ContextApi));
        var sink = manager.Current;
        var key = Slot<KeyCall>(sink, 6);
        var focus = Slot<FocusCall>(sink, 3);
        void Pass() {
            Check(key(sink, ptr, (UIntPtr)65, IntPtr.Zero, out int eaten) == 0 && eaten == 0, "access pass");
        }
        try {
            Pass();
            manager.Top = new Context();
            Pass();
            manager.Top = ctx;
            Check(focus(sink, 0) == 0, "focus lost");
            Pass();
            Check(ctx.StatusCalls == 0, "inactive context queried");
            Check(focus(sink, 1) == 0, "focus gained");
            ctx.Flags = 1;
            Pass();
            ctx.Flags = 2;
            Pass();
            ctx.Flags = 0;
            ctx.Result = -1;
            Pass();
            Check(ctx.StatusCalls == 3 && ctx.ViewCalls == 0, "status gate");
            ctx.Result = 0;
            Pass();
            Check(ctx.StatusCalls == 4 && ctx.ViewCalls == 1 && ctx.Reads == 1, "view gate");
            foreach (int scope in new int[] { 31, 61, 63, 64, 65, 66, 999 }) {
                ctx.Types = new int[] { 0, scope };
                Pass();
            }
            ctx.Denied = true;
            Pass();
            ctx.CheckLate();
            Check(ctx.Requests == 9 && ctx.Reads == 8 && ctx.ViewCalls == 1, "scope gate");
            ctx.Denied = false;
            ctx.Types = new int[] { 57 };
            ctx.DuringRead = () => {
                focus(sink, 0);
                focus(sink, 1);
            };
            Pass();
            Check(ctx.Reads == 9 && ctx.ViewCalls == 1, "focus reentry");
        } finally {
            manager.Top = null;
            Marshal.Release(ptr);
        }
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr CreateWindowExW(uint ex, string cls, string title, uint style,
        int x, int y, int w, int h, IntPtr parent, IntPtr menu, IntPtr inst, IntPtr param);
    [DllImport("user32.dll")] private static extern IntPtr SetFocus(IntPtr handle);
    [DllImport("user32.dll")] private static extern IntPtr GetFocus();
    [DllImport("user32.dll")] private static extern bool DestroyWindow(IntPtr handle);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int Bind(IntPtr obj, byte[] bytes, UIntPtr length);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern IntPtr SendMessageW(IntPtr window, uint msg, IntPtr arg, IntPtr text);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern int GetWindowTextW(IntPtr window, System.Text.StringBuilder output, int size);

    [StructLayout(LayoutKind.Sequential)]
    public struct Box { public int Left, Top, Right, Bottom; }
    private delegate bool Visit(IntPtr window, IntPtr state);
    [DllImport("user32.dll")] private static extern bool EnumThreadWindows(uint thread, Visit visit, IntPtr data);
    [DllImport("kernel32.dll")] private static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] private static extern bool GetWindowRect(IntPtr window, out Box box);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetClassName(IntPtr window, System.Text.StringBuilder name, int size);

    private static Box Panel(Context ctx, bool visible) {
        int count = 0;
        Box bounds = default;
        ctx.VisiblePanel = IntPtr.Zero;
        EnumThreadWindows(GetCurrentThreadId(), (window, _) => {
            var name = new System.Text.StringBuilder(32);
            if (IsWindowVisible(window) && GetClassName(window, name, 32) == 6
                && name.ToString().Equals("Static", StringComparison.OrdinalIgnoreCase)
                && GetWindowRect(window, out bounds)) {
                ctx.VisiblePanel = window;
                count++;
            }
            return true;
        }, IntPtr.Zero);
        Check(count == (visible ? 1 : 0) && GetFocus() == ctx.Window, "candidate visibility and focus");
        return bounds;
    }

    [DllImport("user32.dll")]
    private static extern bool GetKeyboardState([Out] byte[] keys);
    [DllImport("user32.dll")]
    private static extern bool SetKeyboardState(byte[] keys);
    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern short VkKeyScanW(ushort ch);

    // Benchmarks only use the isolated child's STA and synthetic context.
    private static void MeasureReload(Func<bool> enabled, Action<uint> press, Action clear) {
        long Ticks() => System.Diagnostics.Stopwatch.GetTimestamp();
        void Report(string line) {
            Console.WriteLine(line);
            Console.Out.Flush();
        }
        void Keys(string stage) {
            clear();
            var samples = new long[250];
            for (int i = -25; i < samples.Length; i++) {
                long start = Ticks();
                press(81);
                long end = Ticks();
                press(27);
                if (i >= 0) {
                    samples[i] = end - start;
                }
            }
            Array.Sort(samples);
            long Us(int index) => (long)Math.Round(samples[index] * 1000000.0 /
                System.Diagnostics.Stopwatch.Frequency);
            Report($"keys={stage} n=250 us_p50={Us(124)} p95={Us(237)} p99={Us(247)} max={Us(249)}");
        }
        Check(!enabled(), "reload initial");
        Keys("before");
        Check(!enabled(), "reload baseline");
        for (;;) {
            string command = Console.ReadLine();
            if (command == "end") {
                Check(!enabled(), "reload final");
                Keys("after");
                return;
            }
            if (command == "invalid") {
                var hold = System.Diagnostics.Stopwatch.StartNew();
                do {
                    Check(!enabled(), "reload lost last valid value");
                    System.Threading.Thread.Sleep(5);
                } while (hold.ElapsedMilliseconds < 250);
                Report("retained");
                continue;
            }
            Check(command == "on" || command == "off", "reload control");
            bool desired = command == "on";
            var timeout = System.Diagnostics.Stopwatch.StartNew();
            while (enabled() != desired) {
                Check(timeout.ElapsedMilliseconds < 5000, "reload propagation timeout");
                System.Threading.Thread.Sleep(1);
            }
            Report(Ticks().ToString(System.Globalization.CultureInfo.InvariantCulture));
        }
    }

    public static void RunReloadBench(string path) {
        var service = new Guid("3b9a748e-539a-48be-81aa-2d5ee707f520");
        void RunAndUnload() {
            RunAutomatic(path, service, "急转");
            Check(System.Threading.SpinWait.SpinUntil(() => GetModuleHandleW(path) == IntPtr.Zero,
                10000), "reload module still loaded");
        }
        void Pause(string stage) {
            Console.WriteLine(stage);
            Console.Out.Flush();
            Check(Console.ReadLine() == "go", "reload stage");
        }
        RunAndUnload();
        Pause("unloaded");
        try {
            settingsCase = 8;
            RunAndUnload();
        } finally {
            settingsCase = 0;
        }
        Pause("cycles-start");
        for (int i = 0; i < 20; i++) {
            RunAndUnload();
        }
        Pause("cycles-end");
    }

    private static void KeyboardReplay(Context ctx, IntPtr ptr, IntPtr sink, Action<uint> press) {
        var saved = new byte[256];
        Check(GetKeyboardState(saved), "save keyboard");
        var test = Slot<KeyCall>(sink, 4);
        var testUp = Slot<KeyCall>(sink, 5);
        var down = Slot<KeyCall>(sink, 6);
        var up = Slot<KeyCall>(sink, 7);
        var focus = Slot<FocusCall>(sink, 3);
        void State(params int[] held) {
            var keys = new byte[256];
            foreach (int vk in held) {
                keys[vk] = (byte)(vk == 20 ? 1 : 128);
            }
            Check(SetKeyboardState(keys), "set keyboard");
        }
        void Pass(uint vk, string scenario) {
            Check(test(sink, ptr, (UIntPtr)vk, IntPtr.Zero, out int a) == 0 && a == 0,
                "pass prediction " + scenario);
            Check(down(sink, ptr, (UIntPtr)vk, IntPtr.Zero, out int b) == 0 && b == 0,
                "pass down " + scenario);
        }
        void Begin(uint vk = 16) {
            State(16, vk == 161 ? 161 : 160);
            Check(test(sink, ptr, (UIntPtr)vk, IntPtr.Zero, out int a) == 0 && a == 0,
                "shift down belongs to host");
        }
        void End(bool eligible, uint vk = 16) {
            State();
            for (int i = 0; i < 2; i++) {
                Check(testUp(sink, ptr, (UIntPtr)vk, IntPtr.Zero, out int a) == 0
                    && a == (eligible ? 1 : 0), "shift up prediction");
            }
            Check(up(sink, ptr, (UIntPtr)vk, IntPtr.Zero, out int b) == 0 && b == 0,
                "host receives shift release");
        }
        void Mark(char ch, bool consume) {
            int mapping = VkKeyScanW(ch);
            Check(mapping >= 0 && (mapping >> 8) <= 1, "test layout requires plain or shifted mark");
            bool shifted = (mapping & 256) != 0;
            uint vk = (uint)(mapping & 255);
            if (shifted) {
                Begin();
            }
            if (consume) {
                press(vk);
            } else {
                Pass(vk, "punctuation");
            }
            if (shifted) {
                End(false);
            }
        }
        try {
            State();
            if (settingsCase == 11) {
                StreamInput(ctx, press, () => {
                    Check(test(sink, ptr, (UIntPtr)81, IntPtr.Zero, out int predicted) == 0
                        && predicted == 1, "idle preflight");
                });
                return;
            }
            if (settingsCase == 8) {
                bool Enabled() {
                    State(17);
                    Check(test(sink, ptr, (UIntPtr)190, IntPtr.Zero, out int eaten) == 0
                        && (eaten == 0 || eaten == 1), "reload prediction");
                    return eaten == 1;
                }
                MeasureReload(Enabled, press, () => State());
                Check(ctx.Writes == 0, "reload benchmark wrote text");
                Panel(ctx, false);
                return;
            }
            if (settingsCase == 9 || settingsCase == 10) {
                string expectedWord = settingsCase == 9 ? "墨迹" : "急转";
                var limit = System.Diagnostics.Stopwatch.StartNew();
                do {
                    int before = ctx.Writes;
                    foreach (char key in "QVLF") {
                        press(key);
                    }
                    Panel(ctx, false);
                    Check(ctx.Writes == before + 1, "personal commit count");
                    if (ctx.Written.EndsWith(expectedWord, StringComparison.Ordinal)) {
                        return;
                    }
                    string previous = settingsCase == 9 ? "急转" : "墨迹";
                    Check(ctx.Written.EndsWith(previous, StringComparison.Ordinal), "unexpected personal text");
                    System.Threading.Thread.Sleep(15);
                } while (limit.ElapsedMilliseconds < 10000);
                throw new InvalidOperationException("personal publication timeout");
            }
            if (settingsCase == 6 || settingsCase == 7) {
                bool expectAuto = settingsCase == 6;
                var elapsed = System.Diagnostics.Stopwatch.StartNew();
                do {
                    int before = ctx.Writes;
                    foreach (char key in "QVLF") {
                        press(key);
                    }
                    bool committed = ctx.Writes != before;
                    if (!committed) {
                        Panel(ctx, true);
                        press(27);
                    } else {
                        Check(ctx.Writes == before + 1 && ctx.Written.EndsWith("急转"),
                            "reload host commit");
                    }
                    Panel(ctx, false);
                    if (committed == expectAuto) {
                        return;
                    }
                    System.Threading.Thread.Sleep(15);
                } while (elapsed.ElapsedMilliseconds < 10000);
                throw new InvalidOperationException("reload host timeout");
            }
            if (settingsCase == 5) {
                void Replace(string json, bool valid) {
                    var path = System.IO.Path.Combine(Environment.GetEnvironmentVariable("LOCALAPPDATA"),
                        "KeyInk", "settings.json");
                    var temp = path + ".new";
                    var counter = valid ? changed : rejected;
                    uint before = counter();
                    System.IO.File.WriteAllText(temp, json);
                    System.IO.File.Move(temp, path, true);
                    Check(System.Threading.SpinWait.SpinUntil(() => counter() != before, 10000),
                        "reload publication");
                }
                void TypeWord() {
                    foreach (char key in "QVLF") {
                        press(key);
                    }
                }
                const string manual = "{\"settings.version\":2,\"input.autoCommitUnique\":false}";
                const string auto = "{\"settings.version\":2,\"input.autoCommitUnique\":true}";
                press(81);
                press(86);
                Replace(manual, true);
                press(76);
                press(70);
                Check(ctx.Writes == 1 && ctx.Written == "键墨", "reload pinned original");
                Panel(ctx, false);
                TypeWord();
                Panel(ctx, true);
                Check(ctx.Writes == 1, "reload next manual");
                press(32);
                Replace("{\"settings.version\":2,\"candidate.pageSize\":0}", false);
                TypeWord();
                Panel(ctx, true);
                Check(ctx.Writes == 2, "reload keep last good");
                ctx.QueueWrite = true;
                press(32);
                Check(ctx.Retained != IntPtr.Zero, "reload queued");
                Replace(auto, true);
                ctx.CompleteWrite();
                ctx.QueueWrite = false;
                TypeWord();
                Panel(ctx, false);
                Check(ctx.Writes == 4 && ctx.Written == "键墨键墨键墨键墨", "reload recovery");
                Begin();
                End(true);
                Replace(manual, true);
                Pass(81, "reload preserves English");
                Begin();
                End(true);
                TypeWord();
                Panel(ctx, true);
                press(27);
                Panel(ctx, false);
                void PublishPersonal(int revision, string rows) {
                    var path = System.IO.Path.Combine(Environment.GetEnvironmentVariable("LOCALAPPDATA"),
                        "KeyInk", "personal.v1");
                    string body = "keyink-personal-v1\t" + revision + "\n" + rows;
                    var bytes = System.Text.Encoding.UTF8.GetBytes(body);
                    var digest = System.Security.Cryptography.SHA256.HashData(bytes);
                    string hash = Convert.ToHexString(digest).ToLowerInvariant();
                    System.IO.File.WriteAllText(path + ".new", revision == 0 ? "bad" : hash + "\n" + body);
                    System.IO.File.Move(path + ".new", path, true);
                }
                // A settings publication is a barrier after reading the personal file.
                press(81);
                press(86);
                PublishPersonal(3, "A\tqvlf\t墨迹\nH\tqvlf\t键墨\n");
                Replace(auto, true);
                press(76);
                press(70);
                Panel(ctx, true);
                press(32);
                Check(ctx.Writes == 5 && ctx.Written.EndsWith("键墨"), "personal old composition");
                TypeWord();
                Check(ctx.Writes == 6 && ctx.Written.EndsWith("墨迹"), "personal next composition");
                PublishPersonal(0, "");
                Replace(manual, true);
                TypeWord();
                press(32);
                Check(ctx.Writes == 7 && ctx.Written.EndsWith("墨迹"), "personal corrupt");
                PublishPersonal(2, "");
                Replace(auto, true);
                TypeWord();
                Check(ctx.Writes == 8 && ctx.Written.EndsWith("墨迹"), "personal stale");
                PublishPersonal(4, "");
                Replace(manual, true);
                TypeWord();
                press(32);
                Check(ctx.Writes == 9 && ctx.Written.EndsWith("键墨"), "personal reset");
                Panel(ctx, false);
                return;
            }
            if (settingsCase == 4) {
                Mark('.', false);
                foreach (char key in "AAAAQ") {
                    press(key);
                }
                Panel(ctx, true);
                Check(ctx.Writes == 0, "wait preserves candidates");
                press(55);
                Check(ctx.Written == "庚", "select item seven");
                foreach (char key in "AAAA") {
                    press(key);
                }
                Mark(',', true);
                Check(ctx.Written == "庚甲,", "ASCII mark with composition");
                Begin();
                End(true);
                Pass(65, "English until blur");
                Check(focus(sink, 0) == 0 && focus(sink, 1) == 0, "forget language");
                press(65);
                press(27);
                return;
            }
            if (settingsCase != 0) {
                bool custom = settingsCase == 2;
                foreach (char key in "QVLF") {
                    press(key);
                }
                Panel(ctx, custom);
                if (custom) {
                    press(32);
                }
                Check(ctx.Written == "急转" && ctx.Writes == 1, "unique policy");
                foreach (char key in "AAAA") {
                    press(key);
                }
                Box page = Panel(ctx, true);
                press(34);
                Box tail = Panel(ctx, true);
                Check((page.Bottom - page.Top > tail.Bottom - tail.Top) == custom, "row layout");
                press(81);
                Check(ctx.Written == (custom ? "急转甲" : "急转己"), "fifth key");
                press(27);
                Pass(51, "digit");
                Mark('.', custom);
                State(17);
                if (custom) {
                    Pass(190, "ctrl period disabled");
                } else {
                    press(190);
                }
                State();
                Mark('.', custom);
                Check(ctx.Written == (custom ? "急转甲。。" : "急转己"), "punctuation");
                Begin();
                End(!custom);
                Check(focus(sink, 0) == 0 && focus(sink, 1) == 0, "language focus");
                if (custom) {
                    press(65);
                    press(27);
                } else {
                    Pass(65, "remember English");
                    Begin();
                    End(true);
                }
                return;
            }
            press(65);
            Begin();
            Check(test(sink, ptr, (UIntPtr)16, (IntPtr)(1 << 30), out int repeat) == 0
                && repeat == 0, "shift auto-repeat");
            Panel(ctx, true);
            End(true);
            End(false);
            Panel(ctx, false);
            Pass(65, "english");
            Mark(',', false);
            Begin(161);
            End(true, 161);
            foreach (int key in new int[] {17, 18, 91, 92, 20}) {
                press(65);
                State(key);
                Pass(67, "modifier " + key);
                State();
                Panel(ctx, false);
                Pass(32, "space after chord");
            }
            Begin();
            Pass(65, "shift chord");
            End(false);
            Begin(160);
            Begin(161);
            End(false, 161);
            End(false, 160);
            Begin();
            Check(focus(sink, 0) == 0 && focus(sink, 1) == 0, "shift focus reset");
            End(false);
            Check(ctx.Writes == 0, "shortcuts must not write");
            foreach (char ch in ",.?!;:()") {
                Mark(ch, true);
            }
            press(65);
            press(34);
            Mark('!', true);
            press(66);
            Mark(',', false);
            Mark('/', false);
            Panel(ctx, false);
            const string expected = "，。？！；：（）己！";
            var readback = new System.Text.StringBuilder(32);
            Check(ctx.Writes == 9 && ctx.Written == expected
                && GetWindowTextW(ctx.Window, readback, 32) == expected.Length
                && readback.ToString() == expected, "punctuation readback");
            ctx.QueueWrite = true;
            press(65);
            press(50);
            Mark(',', true);
            Mark('!', true);
            Check(ctx.Writes == 9 && ctx.Retained != IntPtr.Zero, "queued marks");
            ctx.CompleteWrite();
            Check(ctx.Writes == 12 && ctx.Written == expected + "乙，！", "queued order");
            ctx.QueueWrite = false;
            Console.WriteLine("P03.08AB shift/chords/focus/eight-marks/page/no-match OK");
            void TypeCode(string code) {
                foreach (char letter in code) {
                    press(letter);
                }
            }
            string prefix = ctx.Written;
            TypeCode("AAAA");
            press(34);
            press(67);
            Check(ctx.Writes == 13 && ctx.Written == prefix + "庚", "visible-page fifth key");
            Panel(ctx, true);
            press(32);
            Check(ctx.Writes == 14 && ctx.Written == prefix + "庚丙", "fifth key retained");
            TypeCode("AAAA");
            press(50);
            TypeCode("BBBB");
            Panel(ctx, true);
            press(65);
            press(32);
            Check(ctx.Writes == 16 && ctx.Written == prefix + "庚丙乙𡎚墨", "empty restart");
            TypeCode("BBBB");
            press(8);
            press(13);
            TypeCode("AAAA");
            press(27);
            Pass(32, "space after cancellation");
            Panel(ctx, false);
            string complete = prefix + "庚丙乙𡎚墨bbb";
            var combined = new System.Text.StringBuilder(complete.Length + 1);
            Check(ctx.Writes == 17 && ctx.Written == complete
                && GetWindowTextW(ctx.Window, combined, combined.Capacity) == complete.Length
                && combined.ToString() == complete, "combined code readback");
            Console.WriteLine("P03.08C rollover/page/empty/restart/original/escape OK");
        } finally {
            Check(SetKeyboardState(saved), "restore keyboard");
        }
    }

    private static void Replay(Manager manager, byte[] snapshot, bool extended, Action restart, string automatic, Action publish, bool keyboard = false, bool preflightOnly = false,
        Action<long> timing = null, bool retryBusy = false, Action<long, long, long> splitKey = null,
        Action<long, long> preflightTime = null) {
        var ctx = new Context();
        var ptr = Marshal.GetComInterfaceForObject(ctx, typeof(ContextApi));
        var sink = manager.Current;
        var test = Slot<KeyCall>(sink, 4);
        var down = Slot<KeyCall>(sink, 6);
        var previous = GetFocus();
        IntPtr parent = IntPtr.Zero;
        void Press(uint vk) {
            long start = recording == null && timing == null ? 0 : Clock();
            Check(test(sink, ptr, (UIntPtr)vk, IntPtr.Zero, out int predicted) == 0 && predicted == 1, "test key");
            long middle = recording == null && splitKey == null ? 0 : Clock();
            Check(down(sink, ptr, (UIntPtr)vk, IntPtr.Zero, out int eaten) == 0 && eaten == 1, "down key");
            if (recording != null) {
                long end = Clock();
                recording[position++] = middle - start;
                recording[position++] = end - middle;
            }
            if (splitKey != null) {
                long end = Clock();
                splitKey(start, middle, end);
                splitKey = null;
                timing?.Invoke(end - start);
            } else {
                timing?.Invoke(Clock() - start);
            }
        }
        try {
            manager.Top = ctx;
            parent = CreateWindowExW(0, "Static", "", 0x80000000, 0, 0, 640, 40,
                IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
            Check(parent != IntPtr.Zero, "hidden parent");
            // WS_CHILD | ES_AUTOHSCROLL, owned by the hidden test window.
            ctx.Window = CreateWindowExW(0, "Edit", "", 0x40000080, 0, 0, 640, 40,
                parent, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
            SetFocus(ctx.Window);
            Check(ctx.Window != IntPtr.Zero && GetFocus() == ctx.Window, "hidden edit focus");
            if (preflightOnly) {
                long start = preflightTime == null ? 0 : Clock();
                Check(test(sink, ptr, (UIntPtr)81, IntPtr.Zero, out int consumed) == 0 &&
                    consumed == 1 && ctx.Writes == 0, "processor preflight");
                preflightTime?.Invoke(start, Clock());
                return;
            }
            if (keyboard || settingsCase != 0) {
                KeyboardReplay(ctx, ptr, sink, Press);
                return;
            }
            if (publish != null) {
                var testUp = Slot<KeyCall>(sink, 5);
                var pendingUp = Slot<KeyCall>(sink, 7);
                string host = "";
                void ReadBack(string expected, int writes) {
                    var actual = new System.Text.StringBuilder(32);
                    Check(ctx.Writes == writes && GetWindowTextW(ctx.Window, actual, 32) == expected.Length
                        && actual.ToString() == expected, "first-key edit readback");
                    Panel(ctx, false);
                }
                foreach (char key in "QVLFQ") {
                    var vk = (UIntPtr)(uint)key;
                    Check(test(sink, ptr, vk, IntPtr.Zero, out int prediction) == 0
                        && prediction == 0, "pending prediction");
                    if (host.Length == 4) {
                        publish();
                    }
                    Check(down(sink, ptr, vk, IntPtr.Zero, out int pendingEaten) == 0
                        && pendingEaten == 0, "pending down");
                    char letter = char.ToLowerInvariant(key);
                    SendMessageW(ctx.Window, 0x0102, (IntPtr)(int)letter, (IntPtr)1);
                    host += letter;
                    Check(testUp(sink, ptr, vk, IntPtr.Zero, out int predictedUp) == 0
                        && predictedUp == 0 && pendingUp(sink, ptr, vk, IntPtr.Zero, out int pendingReleased) == 0
                        && pendingReleased == 0, "pending up");
                    ReadBack(host, 0);
                }
                foreach (char key in "VLF ") {
                    Press(key);
                }
                ReadBack("qvlfq尾", 1);
                foreach (char key in "QVLF ") {
                    Press(key);
                }
                ReadBack("qvlfq尾键墨", 2);
                return;
            }
            if (automatic != null) {
                if (automatic.Length == 0) {
                    Check(test(sink, ptr, (UIntPtr)65, IntPtr.Zero, out int predicted) == 0
                        && predicted == 0, "unavailable prediction");
                    Check(down(sink, ptr, (UIntPtr)65, IntPtr.Zero, out int passedKey) == 0
                        && passedKey == 0 && ctx.Writes == 0, "unavailable pass-through");
                } else {
                    foreach (char key in "QVLF") {
                        Press(key);
                    }
                    Panel(ctx, true);
                    if (retryBusy) {
                        Check(ctx.Writes == 0, "pending composition");
                        ctx.Reject = true;
                        Press(32);
                        Check(ctx.Writes == 1 && ctx.Written == "", "busy refusal");
                        Panel(ctx, true);
                        ctx.Reject = false;
                    }
                    Press(32);
                    var actual = new System.Text.StringBuilder(32);
                    Check(ctx.Writes == (retryBusy ? 2 : 1) && GetWindowTextW(ctx.Window, actual, 32) == automatic.Length
                        && actual.ToString() == automatic, "automatic readback");
                }
                Panel(ctx, false);
                return;
            }
            if (snapshot != null) {
                var rows = System.Text.Encoding.UTF8.GetString(snapshot).Split('\n');
                string[] page = null;
                int keys = 0, items = 0, commits = 0;
                foreach (string line in rows) {
                    int tab = line.IndexOf('\t');
                    if (tab < 0) {
                        continue;
                    }
                    keys++;
                    foreach (char ch in line) {
                        if (ch == '\t') {
                            items++;
                        }
                    }
                    if (line.StartsWith("fpgc\t", StringComparison.Ordinal)) {
                        page = line.Split('\t');
                    }
                }
                Check(keys == 99054 && items == (extended ? 136240 : 136239), "snapshot size");
                Check(page != null && page.Length == 46, "nine pages");
                var expected = new System.Text.StringBuilder();
                void Select(string code, int index, string value) {
                    foreach (char ch in code) {
                        Press((uint)Char.ToUpperInvariant(ch));
                    }
                    for (int n = 0; n < index / 5; n++) {
                        Press(0x22);
                    }
                    Press(index == 0 ? 32u : (uint)(49 + index % 5));
                    expected.Append(value);
                    commits++;
                    Check(ctx.Writes == commits && ctx.Written == expected.ToString(), "candidate sequence");
                }
                string shortCodes = "工了以在有地一上不是中国同民为这我的要和产发人经主";
                for (int i = 0; i < 25; i++) {
                    Select(((char)('a' + i)).ToString(), 0, shortCodes[i].ToString());
                }
                Select("qvfp", 0, "键");
                Select("lfof", 0, "墨");
                Select("qvlf", 0, extended ? "键墨" : "急转");
                Select("qvlf", extended ? 2 : 1, "𤱚");
                for (int i = 0; i < 45; i++) {
                    Select("fpgc", i, page[i + 1]);
                }
                if (longReplay) {
                    int pairs = 0;
                    foreach (string row in rows) {
                        int tab = row.IndexOf('\t');
                        if (tab < 1 || row.StartsWith("qvlf\t", StringComparison.Ordinal)) {
                            continue;
                        }
                        string[] fields = row.Split('\t');
                        Select("qvlf", 0, "急转");
                        Select(fields[0], 0, fields[1]);
                        if (++pairs == 256) {
                            break;
                        }
                    }
                    Check(pairs == 256 && commits == 586, "continuous input count");
                }
                var actual = new System.Text.StringBuilder(expected.Length + 1);
                Check(GetWindowTextW(ctx.Window, actual, actual.Capacity) == expected.Length
                    && actual.ToString() == expected.ToString(), "full table Edit readback");
                Console.WriteLine($"P03.04B2d keys={keys} items={items} commits={commits} pages=9 readback OK");
                return;
            }
            var notify = Slot<FocusCall>(sink, 3);
            var up = Slot<KeyCall>(sink, 7);
            Panel(ctx, false);
            Check(test(sink, ptr, (UIntPtr)32, IntPtr.Zero, out int idle) == 0 && idle == 0
                && ctx.Retained == IntPtr.Zero && ctx.Writes == 0, "clean host entry");
            ctx.Missing = true;
            Press(65);
            Panel(ctx, false);
            int before = ctx.Extents;
            ctx.Missing = false;
            Check(up(sink, ptr, (UIntPtr)65, IntPtr.Zero, out int released) == 0
                && released == 0 && ctx.Extents == before + 1, "layout retry");
            Box first = Panel(ctx, true);
            IntPtr original = ctx.VisiblePanel;
            ctx.Offset = 40;
            Press(34);
            Box last = Panel(ctx, true);
            Check(last.Left == first.Left + 40 && last.Bottom - last.Top < first.Bottom - first.Top,
                "page size and caret move");
            Check(original != IntPtr.Zero && ctx.VisiblePanel == original, "same popup after page");
            for (int i = 0; i < 20; i++) {
                Press(33);
                Box large = Panel(ctx, true);
                Check(ctx.VisiblePanel == original && large.Bottom == first.Bottom, "reuse large");
                Press(34);
                Box small = Panel(ctx, true);
                Check(ctx.VisiblePanel == original && small.Bottom == last.Bottom, "reuse small");
            }
            Console.WriteLine("P03.05D same HWND across 41 page changes OK");
            ctx.Clipped = true;
            Press(33);
            Panel(ctx, false);
            before = ctx.Extents;
            for (int attempt = 0; attempt < 2; attempt++) {
                Check(up(sink, ptr, (UIntPtr)33, IntPtr.Zero, out int pass) == 0 && pass == 0,
                    "release stays unconsumed");
            }
            Check(ctx.Extents == before + 1, "only one retry");
            Panel(ctx, false);
            ctx.Clipped = false;
            Press(34);
            Panel(ctx, true);
            Press(27);
            Panel(ctx, false);
            Press(65);
            Panel(ctx, true);
            Check(notify(sink, 0) == 0, "blur");
            Panel(ctx, false);
            Check(notify(sink, 1) == 0, "focus");
            ctx.DuringExtent = () => { notify(sink, 0); notify(sink, 1); };
            Check(down(sink, ptr, (UIntPtr)65, IntPtr.Zero, out _) == 0, "reentrant extent");
            ctx.DuringExtent = null;
            Panel(ctx, false);
            Press(65);
            Panel(ctx, true);
            ctx.Reject = true;
            Press(32);
            Check(ctx.Written == "" && ctx.Writes == 1, "refusal");
            Panel(ctx, true);
            ctx.Reject = false;
            Press(32);
            Check(ctx.Written == "𡎚墨" && ctx.Writes == 2, "utf16 retry");
            Panel(ctx, false);
            Press(65);
            ctx.Restrict = true;
            Press(32);
            Panel(ctx, false);
            Check(ctx.Writes == 2, "sensitive at write");
            ctx.Restrict = false;
            ctx.Types = new int[] { 57 };
            Check(test(sink, ptr, (UIntPtr)32, IntPtr.Zero, out int eaten) == 0 && eaten == 0, "stale code");
            var contents = new System.Text.StringBuilder(16);
            Check(GetWindowTextW(ctx.Window, contents, 16) == 3 && contents.ToString() == "𡎚墨",
                "hidden Edit contents");
            ctx.QueueWrite = true;
            void Queue() {
                Press(65);
                Press(32);
                Panel(ctx, false);
                Check(ctx.Retained != IntPtr.Zero && ctx.Writes == 2, "queued only");
            }
            ctx.RefuseQueue = true;
            Queue();
            ctx.CheckLate();
            ctx.RefuseQueue = false;
            Queue();
            Check(notify(sink, 0) == 0 && notify(sink, 1) == 0, "refocus");
            ctx.CompleteWrite();
            Queue();
            ctx.Types = new int[] { 31 };
            ctx.CompleteWrite();
            ctx.Types = new int[] { 57 };
            Queue();
            manager.Top = new Context();
            ctx.CompleteWrite();
            manager.Top = ctx;
            Queue();
            Marshal.Release(ctx.Retained);
            ctx.Retained = IntPtr.Zero;
            Press(32);
            Check(ctx.Writes == 2 && ctx.Retained != IntPtr.Zero, "manual retry");
            ctx.CompleteWrite();
            Check(ctx.Writes == 3 && GetWindowTextW(ctx.Window, contents, 16) == 6
                && contents.ToString() == "𡎚墨𡎚墨", "deferred readback");
            Press(65);
            Press(32);
            Check(ctx.Retained != IntPtr.Zero && ctx.Writes == 3, "first pending");
            Press(65);
            ctx.CompleteWrite();
            Check(ctx.Writes == 4 && ctx.Written == "𡎚墨𡎚墨𡎚墨", "first selection preserved");
            Panel(ctx, true);
            Press(50);
            Check(ctx.Retained != IntPtr.Zero && ctx.Writes == 4, "second candidate queued");
            ctx.CompleteWrite();
            Check(ctx.Writes == 5 && GetWindowTextW(ctx.Window, contents, 16) == 10
                && contents.ToString() == "𡎚墨𡎚墨𡎚墨乙", "new composition survived");
            Panel(ctx, false);
            void Burst() {
                Press(65);
                Press(50);
                IntPtr firstRequest = ctx.Retained;
                Press(65);
                Press(32);
                Press(65);
                Press(51);
                Check(firstRequest != IntPtr.Zero && firstRequest == ctx.Retained, "single request");
                Panel(ctx, false);
            }
            Burst();
            Check(ctx.Writes == 5, "no premature write");
            ctx.CompleteWrite();
            string ordered = "𡎚墨𡎚墨𡎚墨乙乙𡎚墨丙";
            Check(ctx.Writes == 8 && GetWindowTextW(ctx.Window, contents, 16) == 15
                && contents.ToString() == ordered, "burst in order");
            Burst();
            Check(notify(sink, 0) == 0 && notify(sink, 1) == 0, "cancel burst");
            ctx.CompleteWrite();
            Check(ctx.Writes == 8 && ctx.Written == ordered, "stale burst");
            Burst();
            ctx.AfterInsert = () => { ctx.Types = new int[] { 31 }; };
            ctx.CompleteWrite();
            ctx.AfterInsert = null;
            ctx.Types = new int[] { 57 };
            Check(ctx.Writes == 9 && ctx.Written == ordered + "乙", "recheck each insertion");
            Burst();
            ctx.Reject = true;
            ctx.CompleteWrite();
            ctx.Reject = false;
            Check(ctx.Writes == 10 && ctx.Written == ordered + "乙", "stop on refusal");
            for (int index = 0; index < 32; index++) {
                Press(65);
                Press(50);
            }
            Check(test(sink, ptr, (UIntPtr)65, IntPtr.Zero, out int full) == 0 && full == 0,
                "full queue prediction");
            Check(down(sink, ptr, (UIntPtr)65, IntPtr.Zero, out full) == 0 && full == 0,
                "full queue pass-through");
            ctx.CompleteWrite();
            var longText = new System.Text.StringBuilder(80);
            Check(ctx.Writes == 42 && GetWindowTextW(ctx.Window, longText, 80) == 48
                && longText.ToString() == ordered + new string('乙', 33), "preserve admitted words");
            IntPtr primary = ctx.Window;
            void Switch(IntPtr target) {
                ctx.Window = target;
                SetFocus(target);
                Check(target != IntPtr.Zero && GetFocus() == target, "control focus");
            }
            void PassKey(uint vk) {
                Check(test(sink, ptr, (UIntPtr)vk, IntPtr.Zero, out int predicted) == 0 && predicted == 0,
                    "protected prediction");
                Check(down(sink, ptr, (UIntPtr)vk, IntPtr.Zero, out int actual) == 0 && actual == 0,
                    "protected input");
                Panel(ctx, false);
            }
            foreach (uint style in new uint[] { 0x400000a0, 0x40000880, 0x40000080 }) {
                IntPtr other = CreateWindowExW(0, "Edit", "", style, 0, 0, 640, 40,
                    parent, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
                try {
                    Press(65);
                    Press(50);
                    Switch(other);
                    ctx.CompleteWrite();
                    Check(ctx.Writes == 42 && GetWindowTextW(other, contents, 16) == 0,
                        "late write crossed control boundary");
                    if (style != 0x40000080) {
                        PassKey(65);
                    }
                    Switch(primary);
                    Press(65);
                    Panel(ctx, true);
                    Switch(other);
                    PassKey(32);
                    Check(ctx.Retained == IntPtr.Zero, "no inherited composition");
                } finally {
                    Switch(primary);
                    DestroyWindow(other);
                }
            }
            Press(65);
            Press(50);
            Press(65);
            Panel(ctx, true);
            Check(ctx.Retained != IntPtr.Zero, "pending request before restart");
            PendingCheckpoint?.Invoke();
            restart();
            Check(manager.Current == sink, "same processor reactivated");
            Panel(ctx, false);
            ctx.CompleteWrite();
            Check(ctx.Writes == 42, "stale callback after restart");
            PassKey(32);
            ctx.QueueWrite = false;
            Press(65);
            Press(50);
            Check(ctx.Writes == 43 && GetWindowTextW(primary, longText, 80) == 49
                && longText.ToString() == ordered + new string('乙', 34), "fresh write after restart");
            Panel(ctx, false);
            Console.WriteLine("P03.06A password/readonly/second Edit/restart/recovery OK");
            Console.WriteLine("P03.05C ordered burst/blur/recheck/refusal/capacity OK");
            Console.WriteLine("P03.05B layout/retry/page/blur/reentry/hide OK");
            Console.WriteLine("P03.04B3 queue/refuse/focus/scope/context/drop/duplicate/new-key/number/readback OK");
            Console.WriteLine("P03.04B2c hidden Edit + native routing + reject/retry + sensitive revocation OK");
        } finally {
            manager.Top = null;
            SetFocus(previous);
            if (ctx.Window != IntPtr.Zero) {
                DestroyWindow(ctx.Window);
            }
            if (parent != IntPtr.Zero) {
                DestroyWindow(parent);
            }
            Marshal.Release(ptr);
        }
    }

    private static void ExerciseProcessor(GetClass get, CanUnload unload, Guid clsid, IntPtr module, byte[] snapshot, bool extended, string automatic, Action releaseGate) {
        Guid factoryId = new Guid("00000001-0000-0000-C000-000000000046");
        Guid tip = new Guid("AA80E7F7-2021-11D2-93E0-0060B067B86E");
        Guid unknown = new Guid("00000000-0000-0000-C000-000000000046");
        var test = new Manager();
        IntPtr manager = Marshal.GetIUnknownForObject(test);
        const uint client = 42;
        try {
            IntPtr f = Factory(get, factoryId, clsid);
            Check(Slot<Create>(f, 3)(f, IntPtr.Zero, ref tip, out IntPtr obj) == 0, "create processor");
            Check(Release(f) == 0, "drop processor factory");
            var qi = Slot<Query>(obj, 0);
            Check(qi(obj, ref unknown, out IntPtr identity) == 0 && identity == obj, "processor identity");
            Check(qi(identity, ref tip, out IntPtr same) == 0 && same == obj, "processor roundtrip");
            Check(Release(identity) == 2 && Release(same) == 1, "processor QI balance");
            var start = Slot<Activate>(obj, 3);
            var stop = Slot<Deactivate>(obj, 4);
            Check(start(obj, IntPtr.Zero, 1) == unchecked((int)0x80004003), "missing manager");
            Check(start(obj, manager, 0) == unchecked((int)0x80070057), "null client");
            Check(stop(obj) == 1, "idle stop");
            Check(start(obj, manager, 7) == unchecked((int)0x80070057), "advise rejection");
            Check(stop(obj) == 1 && test.Current == IntPtr.Zero, "failed advise rollback");
            if (clsid == new Guid("3b9a748e-539a-48be-81aa-2d5ee707f520")) {
                if (automatic == null) {
                    var bind = Marshal.GetDelegateForFunctionPointer<Bind>(NativeLibrary.GetExport(module, "KeyInkBindSnapshot"));
                    var data = snapshot ?? System.Text.Encoding.UTF8.GetBytes("keyink-v1\na\t𡎚墨\t乙\t丙\t丁\t戊\t己\naaaa\t甲\t乙\t丙\t丁\t戊\t庚\nc\t丙\n");
                    Check(bind(obj, data, (UIntPtr)data.Length) == 0, "snapshot");
                    Check(bind(obj, data, (UIntPtr)3) < 0, "bad snapshot");
                }
            }
            int activation = start(obj, manager, client);
            Check(activation == 0 && unload() == 1, $"activate: 0x{activation:X8}");
            if (clsid == new Guid("3b9a748e-539a-48be-81aa-2d5ee707f520")) {
                Check(Slot<Query>(test.Current, 0)(test.Current, ref unknown, out IntPtr owner) == 0
                    && owner == obj, "sink identity");
                Release(owner);
                for (int slot = 4; slot <= 7; ++slot) {
                    var key = Slot<KeyCall>(test.Current, slot);
                    Check(key(test.Current, IntPtr.Zero, (UIntPtr)65, IntPtr.Zero, out int eaten) == 0
                        && eaten == 0, "unknown context consumed");
                }
                Action publish = null;
                if (automatic != null) {
                    var status = Marshal.GetDelegateForFunctionPointer<SnapshotStatus>(
                        NativeLibrary.GetExport(module, "KeyInkSnapshotStatus"));
                    void WaitReady() {
                        Check(System.Threading.SpinWait.SpinUntil(() => status(obj) != 0, 10000),
                            "automatic load timed out");
                        Check(status(obj) == (automatic.Length == 0 ? -1 : 1), "automatic status");
                    }
                    if (releaseGate == null) {
                        WaitReady();
                    } else {
                        Check(status(obj) == 0, "expected pending activation");
                        publish = () => {
                            Check(status(obj) == 0, "early publication");
                            releaseGate();
                            WaitReady();
                        };
                    }
                }
                CheckAccess(test);
                if (snapshot == null && automatic == null) {
                    Replay(test, null, false, null, null, null, true);
                }
                Replay(test, snapshot, extended, () => {
                    Check(stop(obj) == 0 && test.Current == IntPtr.Zero && unload() == 1, "stop pending");
                    Check(start(obj, manager, client) == 0, "restart with pending request");
                }, automatic, publish);
                test.FailOnce = true;
                Check(stop(obj) < 0 && test.Current != IntPtr.Zero && unload() == 1, "retain on failure");
            }
            Check(start(obj, manager, client) == unchecked((int)0x8000FFFF), "double activate");
            Check(stop(obj) == 0 && stop(obj) == 1, "deactivate twice");
            Check(start(obj, manager, client) == 0 && stop(obj) == 0, "reactivate");
            int expected = clsid == new Guid("3b9a748e-539a-48be-81aa-2d5ee707f520") && snapshot == null && automatic == null ? 3 : 2;
            Check(test.Count == expected && test.Current == IntPtr.Zero, "pairing");
            Check(Release(obj) == 0 && unload() == 0, "processor cleanup");
        } finally {
            Marshal.Release(manager);
        }
    }

    public static void Run(string path) {
        Run(path, new Guid("a8c9f20e-680b-4ab8-8aa5-f8be0fa8d641"));
    }

    public static void Run(string path, Guid service) {
        RunSnapshot(path, service, null, false);
    }

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int SnapshotStatus(IntPtr obj);

    // A fresh STA child process owns all processors and the module.
    public static void RunHosts(string path) {
        RunProcessors(path, null);
    }

    // Isolated STA only. The controller sees counters and QPC ticks, never text.
    [ThreadStatic]
    private static long[] recording;
    [ThreadStatic]
    private static int position;
    private static long Clock() => System.Diagnostics.Stopwatch.GetTimestamp();

    [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.NoInlining)]
    private static void EmptyCall() { }

    [DllImport("kernel32.dll")]
    private static extern IntPtr GetCurrentThread();
    [DllImport("kernel32.dll")]
    private static extern bool GetThreadTimes(IntPtr thread, out long created, out long exited,
        out long kernel, out long user);

    private static long ThreadCpu() {
        Check(GetThreadTimes(GetCurrentThread(), out _, out _, out long kernel, out long user),
            "thread times");
        return kernel + user;
    }

    private static void StreamInput(Context ctx, Action<uint> press, Action preflight) {
        long Now() => System.Diagnostics.Stopwatch.GetTimestamp();
        long hz = System.Diagnostics.Stopwatch.Frequency;
        void Send(string message) {
            Console.WriteLine(message);
            Console.Out.Flush();
        }
        bool split = Environment.GetEnvironmentVariable("KEYINK_STREAM_SPLIT") == "1";
        bool resources = Environment.GetEnvironmentVariable("KEYINK_RESOURCE") == "1";
        var sample = new long[resources ? 16 : 14];
        var longest = new long[sample.Length];
        long cpuStart = 0;
        void Prepare() {
            Array.Clear(sample, 0, sample.Length);
            sample[10] = -1;
            long clock = Now();
            EmptyCall();
            sample[13] = Now() - clock;
            position = 0;
            recording = sample;
            if (resources) {
                long probe = Now();
                cpuStart = ThreadCpu();
                sample[15] = Now() - probe;
            }
        }
        void Finish(long elapsed, bool maximum) {
            recording = null;
            if (resources) {
                sample[14] = ThreadCpu() - cpuStart;
                Check(sample[14] >= 0, "thread clock regression");
            }
            Check(position == 10 && sample[10] >= 0 && sample[10] <= sample[9], "nested insert");
            long sum = sample[11] + sample[12];
            for (int i = 0; i < 10; i++) {
                sum += sample[i];
            }
            Check(sum <= elapsed, "segment budget");
            if (maximum) {
                sample.CopyTo(longest, 0);
            }
        }
        string Commit(bool held, char selection) {
            int before = ctx.Writes;
            ctx.Written = "";
            foreach (char key in held ? "VLF" : "QVLF") {
                press(key);
            }
            Check(ctx.Writes == before, "unexpected early commit");
            press(selection);
            Check(ctx.Writes == before + 1, "stream commit count");
            long read = recording == null ? 0 : Now();
            var actual = new System.Text.StringBuilder(16);
            Check(GetWindowTextW(ctx.Window, actual, 16) == 2 && actual.ToString() == ctx.Written,
                "stream edit mismatch");
            long clear = recording == null ? 0 : Now();
            Check(SendMessageW(ctx.Window, 12, IntPtr.Zero, IntPtr.Zero) != IntPtr.Zero,
                "clear hidden edit");
            if (recording != null) {
                recording[11] = clear - read;
                recording[12] = Now() - clear;
            }
            return ctx.Written;
        }
        string old = "急转";
        Check(Commit(false, ' ') == old, "baseline");
        Send("ready");
        if (revisionProbe != null) {
            RunFactors(ctx, press, Commit, revisionProbe, preflight);
            return;
        }
        while (true) {
            var command = Console.ReadLine();
            if (command == "stop") {
                break;
            }
            if (resources && command == "before") {
                var control = new long[10];
                int at = 0;
                for (int i = 0; i < control.Length; i++) {
                    Prepare();
                    long started = Now();
                    string observed = Commit(false, ' ');
                    control[i] = Now() - started;
                    bool higher = i == 0 || control[i] > control[at];
                    Finish(control[i], higher);
                    if (higher) {
                        at = i;
                    }
                    Check(observed == old, "pre-update version");
                    System.Threading.Thread.Yield();
                }
                Array.Sort(control);
                Send($"10 {control[4]} {control[9]} {control[9]} {control[9]} {at + 1} {ctx.Writes}");
                Send(string.Join(" ", longest));
                continue;
            }
            Check(command == "live" || command == "hold" || command == "bad", "stream protocol");
            bool held = command != "live";
            bool bad = command == "bad";
            string next = old == "墨迹" ? "键墨" : "墨迹";
            Check(Commit(false, ' ') == old, "before publication");
            if (held) {
                press('Q');
            }
            long armed = Now();
            if (held) {
                Send("armed");
                Check(Console.ReadLine() == "resume", "missing barrier");
                Check(Commit(true, ' ') == old, "pinned composition");
            }
            var ticks = new System.Collections.Generic.List<long>();
            long begin = held ? Now() : armed;
            var ends = new System.Collections.Generic.List<long>();
            long peak = -1, end, lastOld = 0;
            int index = 0;
            while (true) {
                if (split) {
                    Prepare();
                }
                long start = Now();
                string word = Commit(false, ' ');
                end = Now();
                if (split) {
                    Finish(end - start, end - start > peak);
                }
                ends.Add(end);
                ticks.Add(end - start);
                if (end - start > peak) {
                    peak = end - start;
                    index = ticks.Count;
                }
                Check(end - begin < 20 * hz, "publication timeout");
                if (!bad && word == next) {
                    old = next;
                    break;
                }
                Check(word == old, "unexpected version");
                lastOld = end;
                if (!held && ticks.Count == 1) {
                    Send("armed");
                }
                if (bad && end - begin >= hz / 2) {
                    break;
                }
                System.Threading.Thread.Yield();
            }
            Check(long.TryParse(Console.ReadLine(), out long published), "missing clock");
            int overlap = ends.FindAll(t => t >= published).Count;
            string second = old == "墨迹" ? "甲词" : "乙词";
            Check(Commit(false, '2') == second && Commit(false, ' ') == old, "page order");
            ticks.Sort();
            long Rank(int p) => ticks[(int)((ticks.Count * (long)p + 99) / 100) - 1];
            Send($"{begin} {end} {lastOld} {ticks.Count} {Rank(50)} {Rank(95)} {Rank(99)} {peak} {index} {ctx.Writes} {overlap}");
            if (split) {
                Send(string.Join(" ", longest));
                Check(Console.ReadLine() == "steady", "steady barrier");
                int count = ticks.Count;
                ticks.Clear();
                peak = -1;
                for (int i = 1; i <= count; i++) {
                    Prepare();
                    long start = Now();
                    string word = Commit(false, ' ');
                    long duration = Now() - start;
                    Finish(duration, duration > peak);
                    Check(word == old, "steady version");
                    ticks.Add(duration);
                    if (duration > peak) {
                        peak = duration;
                        index = i;
                    }
                    System.Threading.Thread.Yield();
                }
                ticks.Sort();
                Send($"{count} {Rank(50)} {Rank(95)} {Rank(99)} {peak} {index} {ctx.Writes}");
                Send(string.Join(" ", longest));
            }
        }
    }

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate ulong RevisionProbe();
    [ThreadStatic]
    private static RevisionProbe revisionProbe;

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate uint RetiredProbe(uint number);
    [ThreadStatic]
    private static RetiredProbe retiredProbe;

    private static void RunFactors(Context ctx, Action<uint> press, Func<bool, char, string> commit,
        RevisionProbe revision, Action preflight) {
        void VerifyReaders(ulong currentVersion, bool pinned) {
            for (uint i = 1; i < currentVersion; i++) {
                uint expected = pinned && i == 1 ? 2u : 1u;
                Check(retiredProbe(i) == expected, "retired state " + i + " at " + currentVersion);
            }
            Check(retiredProbe((uint)currentVersion) == 0, "active version retired");
        }
        void Signal(string state) {
            Console.WriteLine(state);
            Console.Out.Flush();
        }
        void Await(ulong expected) {
            var limit = System.Diagnostics.Stopwatch.StartNew();
            while (revision() < expected) {
                Check(limit.ElapsedMilliseconds < 15000, "revision timeout");
                System.Threading.Thread.Sleep(5);
            }
            Check(revision() == expected, "revision mismatch");
        }
        string First(ulong n) => n % 2 == 1 ? "墨迹" : "键墨";
        string Second(ulong n) => n % 2 == 1 ? "甲词" : "乙词";
        var group = Console.ReadLine();
        Check(group == "A" || group == "B" || group == "C" || group == "D", "factor group");
        bool typing = group == "B" || group == "D";
        bool update = group == "C" || group == "D";
        ulong current = 1;
        Await(current);
        Check(commit(false, ' ') == First(current) && commit(false, '2') == Second(current), "warm page");
        int writes = ctx.Writes;
        Signal("warm");
        for (int step = 1; step <= 36; step++) {
            Check(Console.ReadLine() == "begin" && revision() == current, "factor start");
            if (typing) {
                press('Q');
            }
            Signal("armed");
            Check(Console.ReadLine() == "run", "factor release");
            ulong next = update ? current + 1 : current;
            if (typing) {
                Check(commit(true, ' ') == First(current), "old composition");
                bool advanced = false;
                for (int i = 0; i < 9; i++) {
                    string word = commit(false, ' ');
                    if (word == First(next)) {
                        advanced = true;
                    } else {
                        Check(!advanced && word == First(current), "page reversal");
                    }
                }
            }
            Await(next);
            if (typing) {
                Check(commit(false, ' ') == First(next) && commit(false, '2') == Second(next),
                    "updated page");
                writes += 12;
            }
            Check(ctx.Writes == writes, "factor writes");
            current = next;
            VerifyReaders(current, group == "C");
            Signal($"{step} {current} {writes}");
        }
        Check(Console.ReadLine() == "stop", "factor stop");
        VerifyReaders(current, group == "C");
        preflight();
        Check(ctx.Writes == writes, "preflight wrote text");
        VerifyReaders(current, false);
        Signal($"readers {group} {current} {writes}");
        Check(commit(false, ' ') == First(current) && commit(false, '2') == Second(current),
            "final page");
    }

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate ulong DropProbe(uint field);

    private static void ProcessorReaders(string scenario, Manager[] managers, Action<int> activate,
        Action<int> deactivate, Action<int> release, Action<string> pause, Counter busy, DropProbe probe,
        DropProbe retirement, DropProbe reclaim) {
        ulong completed = 0;
        var traces = new System.Collections.Generic.List<string>();
        bool paired = busy != null;
        bool handoff = Environment.GetEnvironmentVariable("KEYINK_PAIR") == "handoff";
        var first = new long[4];
        var warm = new long[500];
        int count = 0;
        bool late = scenario == "late" || scenario == "stop";
        bool shared = scenario == "shared";
        Check(late || shared || scenario == "early", "processor scenario");
        int retained = 0;
        void Observe(string phase, int index, int mask, long start, long end) {
            if (retirement == null) {
                return;
            }
            Check(end >= start && (mask & retained) == mask, "invalid retirement interval");
            long total = 0;
            bool deferred = reclaim != null && phase == "test" && mask != 0;
            ulong wait = 0;
            if (deferred) {
                completed++;
                // The Test timestamp was captured before this harness-only rendezvous.
                Check(System.Threading.SpinWait.SpinUntil(() => reclaim(0) == completed, 15000),
                    "missing background release");
                wait = reclaim(1);
            }
            for (int bit = 0; bit < 7; bit++) {
                uint field = (uint)(3 * bit);
                long begin = (long)retirement(field);
                long finish = (long)retirement(field + 1);
                bool expected = (mask & (1 << bit)) != 0;
                bool live = (retained & (1 << bit)) != 0;
                Check((begin == 0) == (live && !expected), "retirement state");
                if (expected) {
                    if (deferred) {
                        Check(start <= begin && begin <= finish && finish <= Clock(), "worker bounds");
                        Check(retirement(field + 2) != GetCurrentThreadId() &&
                            retirement(field + 2) == reclaim(2), "watcher thread");
                    } else {
                        Check(start <= begin && begin <= finish && finish <= end, "retirement bounds");
                        Check(retirement(field + 2) == GetCurrentThreadId(), "retirement thread");
                    }
                    total += finish - begin;
                }
            }
            if (!deferred) {
                Check(total <= end - start, "retirement accounting");
            }
            string extra = "";
            if (reclaim != null) {
                ulong peak = reclaim(3);
                Check(reclaim(0) == completed && peak == (completed == 0 ? 0UL : 1UL), "slot accounting");
                extra = $" {wait} {peak}";
            }
            traces.Add($"phase {phase} {index} {System.Diagnostics.Stopwatch.Frequency} {end - start} {mask} {total}" + extra);
        }
        void Verify(int revision, int mask) {
            Check(revisionProbe() == (ulong)revision, "unexpected feed");
            for (int i = 1; i < revision; i++) {
                uint expected = (mask & (1 << (i - 1))) == 0 ? 1u : 2u;
                uint actual = retiredProbe((uint)i);
                Check(actual == expected, $"revision={revision} previous={i} expected={expected} actual={actual}");
            }
            Check(retiredProbe((uint)revision) == 0, "current retired");
        }
        void Point(string stage) {
            Verify(8, retained);
            pause($"{stage} {retained}");
            Verify(8, retained);
        }
        activate(0);
        if (!late) {
            for (int i = 1; i < 4; i++) {
                activate(i);
            }
        }
        pause("ready");
        for (int version = 1; version <= 8; version++) {
            pause($"next {version}");
            Check(System.Threading.SpinWait.SpinUntil(() => revisionProbe() == (ulong)version, 15000),
                "processor revision timeout");
            Verify(version, retained);
            if (late && version <= 3) {
                activate(version);
                retained |= 1 << (version - 1);
            }
            for (int i = 0; i < 4; i++) {
                if (version == (shared ? 4 : 4 + i)) {
                    if (paired) {
                        int keys = 0;
                        void Sample(long ticks) {
                            if (keys++ == 0) {
                                first[i] = ticks;
                            }
                        }
                        Action<long, long, long> Trace(bool retry) {
                            if (probe == null) {
                                return null;
                            }
                            ulong before = probe(0);
                            uint thread = GetCurrentThreadId();
                            return (start, middle, end) => {
                                bool expected = handoff && late && i > 0 &&
                                    (scenario != "late" || i != 1 || retry);
                                ulong drops = probe(0) - before;
                                Check(drops == (expected ? 1UL : 0UL), "unexpected release count");
                                Check(start <= middle && middle <= end, "key ordering");
                                long elapsed = 0, offset = 0;
                                if (expected) {
                                    long begin = (long)probe(1);
                                    long finish = (long)probe(2);
                                    Check(thread == probe(3) && thread == GetCurrentThreadId(), "release thread");
                                    Check(start <= begin && begin <= finish && finish <= middle, "release outside Test");
                                    elapsed = finish - begin;
                                    offset = begin - start;
                                }
                                traces.Add($"drop {i} {(retry ? 1 : 0)} {System.Diagnostics.Stopwatch.Frequency} " +
                                    $"{middle - start} {end - middle} {drops} {elapsed} {offset}");
                            };
                        }
                        if (scenario == "late" && i == 1) {
                            Check(busy() == (handoff ? 1u : 0u), "wrong diagnostic build");
                            Replay(managers[i], null, false, null, "词1", null, timing: Sample,
                                retryBusy: true, splitKey: Trace(false));
                            Check(keys == 6, "busy sequence");
                        }
                        Replay(managers[i], null, false, null, "词" + version, null, timing: Sample,
                            splitKey: Trace(keys == 6));
                        Check(keys == (scenario == "late" && i == 1 ? 11 : 5), "first timing");
                        if (handoff && late && i > 0) {
                            retained &= ~(1 << (i - 1));
                            Verify(version, retained);
                        }
                    } else {
                        Replay(managers[i], null, false, null, "词" + version, null);
                    }
                    retained |= 1 << (version - 1);
                }
            }
        }
        Point("held");
        foreach (Manager manager in managers) {
            var sink = manager.Current;
            var focus = Slot<FocusCall>(sink, 3);
            Check(focus(sink, 0) == 0, "processor blur");
            Verify(8, retained);
            Check(focus(sink, 1) == 0, "processor refocus");
            Verify(8, retained);
        }
        Point("focus");
        if (scenario != "stop") {
            for (int i = 0; i < 4; i++) {
                int mask = shared ? (i == 3 ? 8 : 0) : 1 << (3 + i);
                Replay(managers[i], null, false, null, null, null, preflightOnly: true,
                    preflightTime: retirement == null ? null :
                        (start, end) => Observe("test", i, mask, start, end));
                if (!shared || i == 3) {
                    retained &= ~(1 << (shared ? 3 : 3 + i));
                }
                Verify(8, retained);
                Replay(managers[i], null, false, null, "词8", null);
                Verify(8, retained);
            }
        }
        Point("input");
        for (int i = 3; i >= 0; i--) {
            long start = retirement == null ? 0 : Clock();
            deactivate(i);
            if (retirement != null) {
                Observe("inactive", i, 0, start, Clock());
            }
            Verify(8, retained);
        }
        Point("inactive");
        if (paired && scenario != "stop") {
            activate(0);
            Replay(managers[0], null, false, null, "词8", null);
            for (int round = 0; round < 100; round++) {
                Replay(managers[0], null, false, null, "词8", null, timing: ticks => warm[count++] = ticks);
            }
            Check(count == warm.Length, "warm timing");
            Array.Sort(warm);
            deactivate(0);
            Verify(8, retained);
        }
        for (int i = 3; i >= 0; i--) {
            int mask = late && !handoff && i > 0 ? 1 << (i - 1) : 0;
            if (scenario == "stop") {
                mask |= 1 << (i + 3);
            }
            long start = retirement == null ? 0 : Clock();
            release(i);
            if (retirement != null) {
                Observe("release", i, mask, start, Clock());
            }
            if (late && i > 0) {
                retained &= ~(1 << (i - 1));
            }
            if (scenario == "stop") {
                retained &= ~(1 << (i + 3));
            }
            Verify(8, retained);
        }
        Check(retained == 0, "remaining processor reader");
        Point("released");
        if (paired) {
            pause($"ticks {System.Diagnostics.Stopwatch.Frequency} {string.Join(" ", first)} " +
                $"{count} {warm[249]} {warm[474]} {warm[494]} {warm[499]}");
            foreach (var line in traces) {
                pause(line);
            }
        }
    }

    public static void RunStream(string path) {
        RunProcessors(path, null, false, true);
    }

    public static void RunReloadHosts(string path) {
        RunProcessors(path, null, true);
    }

    public static void RunProcessors(string path, Action<int> replace) {
        RunProcessors(path, replace, false);
    }

    private static void RunProcessors(string path, Action<int> replace, bool reload, bool stream = false) {
        IntPtr module = NativeLibrary.Load(path);
        var unload = Marshal.GetDelegateForFunctionPointer<CanUnload>(
            NativeLibrary.GetExport(module, "DllCanUnloadNow"));
        var get = Marshal.GetDelegateForFunctionPointer<GetClass>(
            NativeLibrary.GetExport(module, "DllGetClassObject"));
        var status = Marshal.GetDelegateForFunctionPointer<SnapshotStatus>(
            NativeLibrary.GetExport(module, "KeyInkSnapshotStatus"));
        var service = new Guid("3b9a748e-539a-48be-81aa-2d5ee707f520");
        var tip = new Guid("AA80E7F7-2021-11D2-93E0-0060B067B86E");
        var objects = new IntPtr[4];
        var managers = new Manager[4];
        var pointers = new IntPtr[4];
        void Pause(string stage) {
            Console.WriteLine(stage);
            Console.Out.Flush();
            Check(Console.ReadLine() == "go", "host control");
        }
        void Start(int i) {
            Check(Slot<Activate>(objects[i], 3)(objects[i], pointers[i], 42) == 0, "host activate");
        }
        void Ready(int i, int expected = 1) {
            Check(System.Threading.SpinWait.SpinUntil(() => status(objects[i]) != 0, 15000)
                && status(objects[i]) == expected, "host load");
        }
        void Close(int i) {
            Check(Slot<Deactivate>(objects[i], 4)(objects[i]) == 0
                && managers[i].Current == IntPtr.Zero, "host stop");
            Check(Release(objects[i]) == 0, "host retained");
            Marshal.Release(pointers[i]);
        }
        var factory = Factory(get, new Guid("00000001-0000-0000-C000-000000000046"), service);
        for (int i = 0; i < objects.Length; i++) {
            managers[i] = new Manager();
            pointers[i] = Marshal.GetIUnknownForObject(managers[i]);
            Check(Slot<Create>(factory, 3)(factory, IntPtr.Zero, ref tip, out objects[i]) == 0,
                "host create");
        }
        Check(Release(factory) == 0 && unload() == 1, "host factory");
        if (stream) {
            if (Environment.GetEnvironmentVariable("KEYINK_FACTOR") == "1") {
                retiredProbe = Marshal.GetDelegateForFunctionPointer<RetiredProbe>(
                    NativeLibrary.GetExport(module, "KeyInkTestRetired"));
                Check(retiredProbe(0) == 0 && retiredProbe(1) == 0, "fresh diagnostic");
                revisionProbe = Marshal.GetDelegateForFunctionPointer<RevisionProbe>(
                    NativeLibrary.GetExport(module, "KeyInkTestRevision"));
                var publish = Marshal.GetDelegateForFunctionPointer<ReleaseGate>(
                    NativeLibrary.GetExport(module, "KeyInkTestPublish"));
                publish();
                var scenario = Environment.GetEnvironmentVariable("KEYINK_PROCESSORS");
                if (!string.IsNullOrEmpty(scenario)) {
                    Counter busy = null;
                    if (!string.IsNullOrEmpty(Environment.GetEnvironmentVariable("KEYINK_PAIR"))) {
                        busy = Marshal.GetDelegateForFunctionPointer<Counter>(
                            NativeLibrary.GetExport(module, "KeyInkTestBusy"));
                    }
                    bool trace = Environment.GetEnvironmentVariable("KEYINK_DROP_TRACE") == "1";
                    ProcessorReaders(scenario, managers, i => {
                        Start(i);
                        Ready(i);
                    }, i => {
                        Check(Slot<Deactivate>(objects[i], 4)(objects[i]) == 0 &&
                            managers[i].Current == IntPtr.Zero, "reader deactivate");
                    }, i => {
                        Check(Release(objects[i]) == 0, "reader release");
                        Marshal.Release(pointers[i]);
                    }, Pause, busy, trace
                        ? Marshal.GetDelegateForFunctionPointer<DropProbe>(NativeLibrary.GetExport(module, "KeyInkTestDrop"))
                        : null, trace
                        ? Marshal.GetDelegateForFunctionPointer<DropProbe>(NativeLibrary.GetExport(module, "KeyInkTestRetirement"))
                        : null, Environment.GetEnvironmentVariable("KEYINK_RECLAIM") == "reclaim"
                        ? Marshal.GetDelegateForFunctionPointer<DropProbe>(NativeLibrary.GetExport(module, "KeyInkTestReclaim"))
                        : null);
                    revisionProbe = null;
                    retiredProbe = null;
                    Check(unload() == 0, "reader cleanup");
                    NativeLibrary.Free(module);
                    Console.WriteLine("done");
                    return;
                }
            }
            Start(0);
            Ready(0);
            try {
                settingsCase = 11;
                Replay(managers[0], null, false, null, null, null);
            } finally {
                settingsCase = 0;
                revisionProbe = null;
                retiredProbe = null;
            }
            Close(0);
            for (int i = 1; i < objects.Length; i++) {
                Check(Release(objects[i]) == 0, "unused processor");
                Marshal.Release(pointers[i]);
            }
            Check(unload() == 0, "stream cleanup");
            NativeLibrary.Free(module);
            Console.WriteLine("done");
            return;
        }
        if (replace == null) {
            Pause("before");
            Start(0);
            Ready(0);
            Pause("one");
            for (int i = 1; i < objects.Length; i++) {
                Start(i);
            }
            for (int i = 1; i < objects.Length; i++) {
                Ready(i);
            }
            Pause("four");
        } else {
            for (int i = 0; i < objects.Length; i++) {
                replace(i);
                Start(i);
                Ready(i, i == 3 ? -1 : 1);
            }
        }
        string[] versions = { "急转", "键墨", "急转", "" };
        for (int i = 0; i < objects.Length; i++) {
            Replay(managers[i], null, false, null, replace == null ? "急转" : versions[i], null);
        }
        void VerifyReload(int count, int mode) {
            try {
                settingsCase = mode;
                for (int i = 0; i < count; i++) {
                    Replay(managers[i], null, false, null, "急转", null);
                }
            } finally {
                settingsCase = 0;
            }
        }
        if (reload) {
            Pause("manual");
            VerifyReload(4, 6);
            Pause("personal");
            VerifyReload(4, 9);
        }
        for (int i = objects.Length - 1; i > 0; i--) {
            Close(i);
        }
        Check(unload() == 1, "remaining processor");
        if (reload) {
            Pause("reset");
            VerifyReload(1, 10);
            Pause("scale");
            for (int sample = 0; sample < 66; sample++) {
                Check(Console.ReadLine() == "sample", "personal scale command");
                VerifyReload(1, sample % 2 == 0 ? 9 : 10);
                Console.WriteLine(System.Diagnostics.Stopwatch.GetTimestamp());
                Console.Out.Flush();
            }
            Pause("survivor");
            VerifyReload(1, 7);
        }
        bool memory = reload && Environment.GetEnvironmentVariable("KEYINK_HOST_MEMORY") == "1";
        if (memory) {
            Pause("settingsRead");
        }
        Replay(managers[0], null, false, null, "急转", null);
        if (memory) {
            Pause("replayed");
        }
        Close(0);
        Check(unload() == 0, "host cleanup");
        if (memory) {
            Pause("closed");
        }
        NativeLibrary.Free(module);
        if (memory) {
            Pause("unloaded");
        }
        if (replace == null) {
            Console.WriteLine("done");
        }
    }

    [ThreadStatic]
    private static int settingsCase;
    [ThreadStatic]
    private static Counter changed;
    [ThreadStatic]
    private static Counter rejected;

    public static void RunSettings(string path, Guid service, int mode) {
        try {
            settingsCase = mode;
            if (mode == 5) {
                RunCase(path, service, null, false, "键墨", true);
                Check(System.Threading.SpinWait.SpinUntil(() => GetModuleHandleW(path) == IntPtr.Zero,
                    10000), "reload watcher pinned DLL after release");
            } else {
                RunAutomatic(path, service, "急转");
            }
        } finally {
            changed = null;
            rejected = null;
            settingsCase = 0;
        }
    }

    public static void RunAutomatic(string path, Guid service, string expected) {
        RunCase(path, service, null, false, expected);
    }

    [ThreadStatic]
    private static bool longReplay;

    public static void RunContinuous(string path, Guid service, byte[] snapshot) {
        try {
            longReplay = true;
            RunSnapshot(path, service, snapshot, false);
        } finally {
            longReplay = false;
        }
    }

    public static void RunSnapshot(string path, Guid service, byte[] snapshot, bool extended) {
        RunCase(path, service, snapshot, extended, null);
    }

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate void ReleaseGate();

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate uint Counter();

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern bool GetModuleHandleExW(uint flags, string path, out IntPtr handle);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern IntPtr GetModuleHandleW(string path);

    // Called only in an isolated child. No delegate is invoked after Free.
    public static void RunLoading(string path, string mode) {
        var service = new Guid("3b9a748e-539a-48be-81aa-2d5ee707f520");
        if (mode == "recover") {
            RunFirstKey(path, service);
            return;
        }
        IntPtr module = NativeLibrary.Load(path);
        T Export<T>(string name) where T : Delegate {
            return Marshal.GetDelegateForFunctionPointer<T>(NativeLibrary.GetExport(module, name));
        }
        var started = Export<Counter>("KeyInkTestStarted");
        var ready = Export<Counter>("KeyInkReadyCount");
        var status = Export<SnapshotStatus>("KeyInkSnapshotStatus");
        var unload = Export<CanUnload>("DllCanUnloadNow");
        var get = Export<GetClass>("DllGetClassObject");
        var factory = Factory(get, new Guid("00000001-0000-0000-C000-000000000046"), service);
        var tip = new Guid("AA80E7F7-2021-11D2-93E0-0060B067B86E");
        Check(Slot<Create>(factory, 3)(factory, IntPtr.Zero, ref tip, out IntPtr obj) == 0,
            "loading create");
        Check(Release(factory) == 0 && started() == 0 && ready() == 0, "fresh factory");
        var start = Slot<Activate>(obj, 3);
        var stop = Slot<Deactivate>(obj, 4);
        var hosts = new Manager[] { new Manager(), new Manager() };
        int active = -1;
        void ActivateHost(int index) {
            var ptr = Marshal.GetIUnknownForObject(hosts[index]);
            try {
                Check(active == -1 && start(obj, ptr, 42) == 0, "loading activate");
                active = index;
                Check(hosts[index].Current != IntPtr.Zero
                    && hosts[1 - index].Current == IntPtr.Zero, "exclusive sink");
            } finally {
                Marshal.Release(ptr);
            }
        }
        void StopHost() {
            Check(active >= 0 && stop(obj) == 0 && hosts[active].Current == IntPtr.Zero,
                "loading stop");
            active = -1;
        }
        void DropProcessor() {
            Check(Release(obj) == 0 && unload() == 0, "final processor release");
        }
        void Pending() {
            Check(started() == 1 && status(obj) == 0 && ready() == 0, "pending worker");
        }
        ActivateHost(0);
        Check(System.Threading.SpinWait.SpinUntil(() => started() == 1, 10000), "worker entry");
        Pending();
        if (mode == "abort") {
            Console.WriteLine("worker-blocked");
            Console.Out.Flush();
            Console.ReadLine();
            throw new InvalidOperationException("termination expected");
        }
        StopHost();
        Pending();
        if (mode == "detach") {
            DropProcessor();
            NativeLibrary.Free(module);
            // This API cannot load a missing DLL. Flags zero acquires an owned reference.
            Check(GetModuleHandleExW(0, path, out module), "worker lost module");
            PendingModule(module);
            NativeLibrary.Free(module);
            Check(System.Threading.SpinWait.SpinUntil(() => GetModuleHandleW(path) == IntPtr.Zero,
                10000), "worker module still loaded");
            RunFirstKey(path, service);
            return;
        }
        if (mode == "switch") {
            for (int i = 1; i <= 100; i++) {
                ActivateHost(i % 2);
                Pending();
                StopHost();
            }
            Check(hosts[0].Count == 51 && hosts[1].Count == 50, "switch count");
            ActivateHost(1);
        } else if (mode == "bind") {
            var data = System.Text.Encoding.UTF8.GetBytes("keyink-v1\nqvlf\t急转\n");
            Check(Export<Bind>("KeyInkBindSnapshot")(obj, data, (UIntPtr)data.Length) == 0,
                "explicit bind");
        } else {
            Check(mode == "stopped", "unknown loader scenario");
        }
        Export<ReleaseGate>("KeyInkTestPublish")();
        Check(System.Threading.SpinWait.SpinUntil(() => ready() == 1, 10000)
            && status(obj) == 1 && started() == 1, "single publication");
        if (active == -1) {
            Check(hosts[0].Current == IntPtr.Zero && hosts[1].Current == IntPtr.Zero,
                "inactive publication");
            ActivateHost(1);
        }
        Replay(hosts[1], null, false, null, mode == "bind" ? "急转" : "键墨", null);
        StopHost();
        Check(ready() == 1 && started() == 1, "duplicate load");
        DropProcessor();
        NativeLibrary.Free(module);
    }

    private static void PendingModule(IntPtr handle) {
        var entered = Marshal.GetDelegateForFunctionPointer<Counter>(
            NativeLibrary.GetExport(handle, "KeyInkTestStarted"));
        Check(entered() == 1, "unexpected worker count");
        var publish = Marshal.GetDelegateForFunctionPointer<ReleaseGate>(
            NativeLibrary.GetExport(handle, "KeyInkTestPublish"));
        publish();
    }

    public static void RunFirstKey(string path, Guid service) {
        RunCase(path, service, null, false, "键墨", true);
    }

    private static void RunCase(string path, Guid service, byte[] snapshot, bool extended,
        string automatic, bool gated = false) {
        IntPtr module = NativeLibrary.Load(path);
        try {
            var unload = Marshal.GetDelegateForFunctionPointer<CanUnload>(
                NativeLibrary.GetExport(module, "DllCanUnloadNow"));
            var getClass = Marshal.GetDelegateForFunctionPointer<GetClass>(
                NativeLibrary.GetExport(module, "DllGetClassObject"));
            Guid clsid = Guid.Empty;
            Guid iid = new Guid("00000001-0000-0000-C000-000000000046");
            if (unload() != 0) {
                throw new InvalidOperationException("Expected idle server");
            }
            IntPtr output = Marshal.AllocHGlobal(IntPtr.Size);
            try {
                Marshal.WriteIntPtr(output, new IntPtr(1));
                int hr = getClass(ref clsid, ref iid, output);
                if (hr != unchecked((int)0x80040111) || Marshal.ReadIntPtr(output) != IntPtr.Zero) {
                    throw new InvalidOperationException("Unknown class must clear output");
                }
            } finally {
                Marshal.FreeHGlobal(output);
            }
            if (getClass(ref clsid, ref iid, IntPtr.Zero) != unchecked((int)0x80004003)) {
                throw new InvalidOperationException("Expected E_POINTER");
            }
            if (service == new Guid("3b9a748e-539a-48be-81aa-2d5ee707f520")) {
                Check(!NativeLibrary.TryGetExport(module, "KeyInkProbeSink", out _), "probe export");
            }
            Exercise(getClass, unload, service);
            Check(NativeLibrary.TryGetExport(module, "KeyInkTestPublish", out var address) == gated,
                "test gate isolation");
            Check(NativeLibrary.TryGetExport(module, "KeyInkTestStarted", out _) == gated,
                "worker counter isolation");
            Check(NativeLibrary.TryGetExport(module, "KeyInkTestChanges", out var changes) == gated,
                "reload change export isolation");
            Check(NativeLibrary.TryGetExport(module, "KeyInkTestRejects", out var rejects) == gated,
                "reload rejection export isolation");
            Action releaseGate = null;
            if (gated) {
                var gate = Marshal.GetDelegateForFunctionPointer<ReleaseGate>(address);
                if (settingsCase == 5) {
                    changed = Marshal.GetDelegateForFunctionPointer<Counter>(changes);
                    rejected = Marshal.GetDelegateForFunctionPointer<Counter>(rejects);
                    gate();
                } else {
                    releaseGate = () => gate();
                }
            }
            try {
                ExerciseProcessor(getClass, unload, service, module, snapshot, extended, automatic, releaseGate);
            } finally {
                releaseGate?.Invoke();
            }
            if (unload() != 0) {
                throw new InvalidOperationException("Request leaked a reference");
            }
        } finally {
            NativeLibrary.Free(module);
        }
    }
}
