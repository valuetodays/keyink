using System;
using System.Runtime.InteropServices;

public static class ProbeCheck {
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

    private static IntPtr Factory(GetClass get, Guid iid) {
        Guid clsid = new Guid("a8c9f20e-680b-4ab8-8aa5-f8be0fa8d641");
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

    private static void Exercise(GetClass get, CanUnload unload) {
        const int NoInterface = unchecked((int)0x80004002);
        Guid unknown = new Guid("00000000-0000-0000-C000-000000000046");
        Guid factoryId = new Guid("00000001-0000-0000-C000-000000000046");
        Guid unsupported = Guid.Empty;
        Factory(get, unsupported);
        Check(unload() == 0, "failed lookup leaked");

        IntPtr f = Factory(get, unknown);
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

        f = Factory(get, factoryId);
        var serverLock = Slot<ServerLock>(f, 4);
        Check(serverLock(f, 1) == 0 && serverLock(f, 1) == 0, "nested locks");
        Check(Release(f) == 0 && unload() == 1, "lock outlives factory");
        f = Factory(get, factoryId);
        Check(serverLock(f, 0) == 0 && Release(f) == 0 && unload() == 1, "one lock remains");
        f = Factory(get, factoryId);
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

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int StartThread(IntPtr self, out uint client);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int ResolveClient(IntPtr self, ref Guid clsid, out uint client);

    private static void ExerciseProcessor(GetClass get, CanUnload unload) {
        Guid factoryId = new Guid("00000001-0000-0000-C000-000000000046");
        Guid tip = new Guid("AA80E7F7-2021-11D2-93E0-0060B067B86E");
        Guid managerClass = new Guid("529A9E6B-6587-4F23-AB9E-9C7D683E3C50");
        Guid managerId = new Guid("AA80E801-2021-11D2-93E0-0060B067B86E");
        Guid unknown = new Guid("00000000-0000-0000-C000-000000000046");
        int hr = CoCreateInstance(ref managerClass, IntPtr.Zero, 1, ref managerId, out IntPtr manager);
        Check(hr == 0 && manager != IntPtr.Zero, $"ITfThreadMgr creation: 0x{hr:X8}");
        uint app = 0;
        try {
            Check(Slot<StartThread>(manager, 3)(manager, out app) == 0 && app != 0, "thread activation");
            Guid ids = new Guid("D60A7B49-1B9F-4BE2-B702-47E9DC05DEC3");
            Guid clsid = new Guid("A8C9F20E-680B-4AB8-8AA5-F8BE0FA8D641");
            Check(Slot<Query>(manager, 0)(manager, ref ids, out IntPtr lookup) == 0, "ITfClientId");
            uint client;
            try {
                int resolve = Slot<ResolveClient>(lookup, 3)(lookup, ref clsid, out client);
                Check(resolve == 0 && client != 0, $"service client: 0x{resolve:X8}");
            } finally {
                Marshal.Release(lookup);
            }
            IntPtr f = Factory(get, factoryId);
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
            int activation = start(obj, manager, client);
            Check(activation == 0 && unload() == 1, $"activate: 0x{activation:X8}");
            Check(start(obj, manager, client) == unchecked((int)0x8000FFFF), "double activate");
            Check(stop(obj) == 0 && stop(obj) == 1, "deactivate twice");
            Check(start(obj, manager, client) == 0 && stop(obj) == 0, "reactivate");
            Check(Release(obj) == 0 && unload() == 0, "processor cleanup");
        } finally {
            if (app != 0) {
                Check(Slot<Deactivate>(manager, 4)(manager) == 0, "thread deactivation");
            }
            Marshal.Release(manager);
        }
    }

    public static void Run(string path) {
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
            Exercise(getClass, unload);
            ExerciseProcessor(getClass, unload);
            if (unload() != 0) {
                throw new InvalidOperationException("Request leaked a reference");
            }
        } finally {
            NativeLibrary.Free(module);
        }
    }
}
