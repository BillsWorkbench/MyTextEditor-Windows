using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using System.Threading;

namespace MyTextEditor;

internal static class Program
{
    private static EditorApp? app;

    [STAThread]
    static void Main()
    {
        Diagnostics.Write("Process starting");
        AppDomain.CurrentDomain.UnhandledException += (_, e) => Diagnostics.Write($"Unhandled CLR exception: {e.ExceptionObject}");
        try
        {
            WinRT.ComWrappersSupport.InitializeComWrappers();
            Diagnostics.Write("COM wrappers ready");
            Application.Start(args =>
            {
                Diagnostics.Write("Application.Start callback");
                var context = new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread());
                SynchronizationContext.SetSynchronizationContext(context);
                app = new EditorApp();
            });
            Diagnostics.Write("Application.Start returned normally");
        }
        catch (Exception ex)
        {
            Diagnostics.Write($"Startup failure: {ex}");
            throw;
        }
    }
}

public sealed partial class EditorApp : Application
{
    private MainWindow? window;

    public EditorApp()
    {
        UnhandledException += (_, e) =>
        {
            Diagnostics.Write($"Unhandled XAML exception: {e.Message}\n{e.Exception}");
        };
        Diagnostics.Write("Initializing application XAML");
        InitializeComponent();
        Diagnostics.Write("WinUI theme resources initialized");
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        Diagnostics.Write("OnLaunched started");
        window = new MainWindow();
        window.Closed += (_, _) => Diagnostics.Write("Main window closed");
        window.Activate();
        Diagnostics.Write("Main window activated");
        if (Environment.GetCommandLineArgs().Contains("--smoke-test")) window.DispatcherQueue.TryEnqueue(async () => await window.RunSmokeTestAsync());
    }
}

internal static class Diagnostics
{
    public static void Write(string message)
    {
        try
        {
            File.AppendAllText(Path.Combine(AppContext.BaseDirectory, "MyTextEditor-diagnostic.log"),
                $"{DateTime.Now:yyyy-MM-dd HH:mm:ss.fff} {message}{Environment.NewLine}");
        }
        catch { /* Diagnostics must never prevent the editor from starting. */ }
    }
}




