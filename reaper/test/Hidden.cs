// Starts a program on a Windows desktop of its own, which is never on the screen: its windows,
// message boxes and helpers can't be seen, take the focus or get a click. For run.ps1.
//
// The program and whatever it starts are in a job that ends with this object or with the process
// that made it, so nothing invisible is left running.
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;

public class Hidden : IDisposable {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct StartupInfo {
    public int Size; public string Reserved, Desktop, Title;
    public int X, Y, Width, Height, Columns, Rows, Fill, Flags;
    public short Show, Reserved2; public IntPtr Reserved3, Input, Output, Error;
  }
  [StructLayout(LayoutKind.Sequential)]
  struct ProcessInfo { public IntPtr Process, Thread; public uint Id, ThreadId; }
  delegate bool Visit(IntPtr window, IntPtr data);

  [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
  static extern IntPtr CreateDesktop(string name, IntPtr device, IntPtr mode, int flags, uint access, IntPtr security);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desktop);
  [DllImport("user32.dll")] static extern bool EnumDesktopWindows(IntPtr desktop, Visit visit, IntPtr data);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int size);
  [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
  static extern bool CreateProcess(string program, StringBuilder line, IntPtr processSecurity, IntPtr threadSecurity, bool inherit,
    uint flags, IntPtr environment, string folder, ref StartupInfo startup, out ProcessInfo process);
  [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr CreateJobObject(IntPtr security, string name);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool SetInformationJobObject(IntPtr job, int kind, byte[] limits, int size);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool SetProcessAffinityMask(IntPtr process, UIntPtr mask);
  [DllImport("kernel32.dll")] static extern uint ResumeThread(IntPtr thread);
  [DllImport("kernel32.dll")] static extern bool TerminateProcess(IntPtr process, uint code);
  [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);

  const uint Suspended = 0x4, BelowNormal = 0x4000, AllAccess = 0x10000000;
  const int ExtendedLimits = 9, LimitFlags = 16, KillOnClose = 0x2000;

  IntPtr desktop, job;
  ProcessInfo process;
  public uint Id { get { return process.Id; } }
  public bool HasExited { get { return WaitForSingleObject(process.Process, 0) == 0; } }

  // Below normal priority and only on the processors in the mask, from its first moment on. With
  // `show`, on the usual desktop.
  public Hidden(string program, string arguments, uint processors, bool show) {
    try {
      var startup = new StartupInfo();
      startup.Size = Marshal.SizeOf(typeof(StartupInfo));
      if (!show) {
        startup.Desktop = "reaper-test-" + Guid.NewGuid().ToString("N");
        desktop = CreateDesktop(startup.Desktop, IntPtr.Zero, IntPtr.Zero, 0, AllAccess, IntPtr.Zero);
        Check(desktop != IntPtr.Zero);
      }
      job = CreateJobObject(IntPtr.Zero, null);
      Check(job != IntPtr.Zero);
      // JOBOBJECT_EXTENDED_LIMIT_INFORMATION, of which only the flags are set.
      var limits = new byte[IntPtr.Size == 8 ? 144 : 112];
      BitConverter.GetBytes(KillOnClose).CopyTo(limits, LimitFlags);
      Check(SetInformationJobObject(job, ExtendedLimits, limits, limits.Length));
      var line = new StringBuilder("\"" + program + "\" " + arguments);
      Check(CreateProcess(program, line, IntPtr.Zero, IntPtr.Zero, false, Suspended | BelowNormal, IntPtr.Zero, null, ref startup, out process));
      // It hasn't run yet, so if one of these fails it never will.
      if (!AssignProcessToJobObject(job, process.Process) || !SetProcessAffinityMask(process.Process, (UIntPtr)processors)) {
        var error = Marshal.GetLastWin32Error();
        TerminateProcess(process.Process, 1);
        throw new Win32Exception(error);
      }
      ResumeThread(process.Thread);
    } catch { Dispose(); throw; }
  }

  static void Check(bool ok) { if (!ok) throw new Win32Exception(Marshal.GetLastWin32Error()); }

  public List<string> Titles() {
    var titles = new List<string>();
    EnumDesktopWindows(desktop, (window, data) => {
      uint owner;
      GetWindowThreadProcessId(window, out owner);
      var text = new StringBuilder(300);
      GetWindowText(window, text, text.Capacity);
      if (owner == process.Id && IsWindowVisible(window) && text.Length > 0) titles.Add(text.ToString());
      return true;
    }, IntPtr.Zero);
    return titles;
  }

  // Ends the program and what it started.
  public void Dispose() {
    if (job != IntPtr.Zero) CloseHandle(job);
    if (process.Process != IntPtr.Zero) {
      WaitForSingleObject(process.Process, 5000);
      CloseHandle(process.Thread);
      CloseHandle(process.Process);
    }
    if (desktop != IntPtr.Zero) CloseDesktop(desktop);
    job = desktop = IntPtr.Zero;
    process = new ProcessInfo();
  }
}
