using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;

// One isolated STA per process. No callback can outlive its work object.
public static class LifecycleCheck {
    [DllImport("kernel32.dll", ExactSpelling = true, CharSet = CharSet.Unicode)]
    private static extern IntPtr GetModuleHandleW(string name);

    [UnmanagedFunctionPointer(CallingConvention.Winapi)]
    private delegate void WorkCallback(IntPtr instance, IntPtr context, IntPtr work);

    [DllImport("kernel32.dll")]
    private static extern IntPtr CreateThreadpoolWork(WorkCallback callback, IntPtr context, IntPtr environment);

    [DllImport("kernel32.dll")]
    private static extern void SubmitThreadpoolWork(IntPtr work);

    [DllImport("kernel32.dll")]
    private static extern void WaitForThreadpoolWorkCallbacks(IntPtr work, int cancel);

    [DllImport("kernel32.dll")]
    private static extern void CloseThreadpoolWork(IntPtr work);

    private static int completed;
    private static readonly WorkCallback Count = (instance, context, work) => {
        Interlocked.Increment(ref completed);
    };

    private static void PoolCycle() {
        int before = Volatile.Read(ref completed);
        IntPtr work = CreateThreadpoolWork(Count, IntPtr.Zero, IntPtr.Zero);
        if (work == IntPtr.Zero) {
            throw new InvalidOperationException("create pool work");
        }
        try {
            SubmitThreadpoolWork(work);
            WaitForThreadpoolWorkCallbacks(work, 0);
            if (Volatile.Read(ref completed) != before + 1) {
                throw new InvalidOperationException("pool callback count");
            }
        } finally {
            CloseThreadpoolWork(work);
        }
    }

    public static void Run(string path, string role) {
        var service = new Guid("3b9a748e-539a-48be-81aa-2d5ee707f520");
        void Cycle() {
            switch (role) {
                case "A":
                case "B":
                    ProbeCheck.RunAutomatic(path, service, "急转");
                    if (!SpinWait.SpinUntil(() => GetModuleHandleW(path) == IntPtr.Zero, 10000)) {
                        throw new InvalidOperationException("module retained");
                    }
                    break;
                case "pool":
                    PoolCycle();
                    break;
                case "idle":
                    break;
                default:
                    throw new ArgumentException("role");
            }
            if (GetModuleHandleW("keyink_tsf.dll") != IntPtr.Zero) {
                throw new InvalidOperationException("unexpected module");
            }
        }

        Cycle();
        int count = 0;
        var timer = new Stopwatch();
        foreach (int target in new[] { 0, 20, 100, 200, 300, 400, 500, 600, 700, 800, 900, 1000 }) {
            timer.Restart();
            while (count < target) {
                Cycle();
                count++;
            }
            timer.Stop();
            Console.WriteLine($"{role} {count} {timer.Elapsed.Ticks} {ThreadPool.ThreadCount}");
            Console.Out.Flush();
            if (Console.ReadLine() != "go") {
                throw new InvalidOperationException("stage handshake");
            }
        }
    }
}
