using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Dispatching;
using WinUIEditor;
using System.Text;

namespace MyTextEditor;

public sealed partial class EditorSurface : UserControl
{
    public EditorSurface()
    {
        InitializeComponent();
        Code.IsTabStop = true;
        Code.Loaded += (_, _) => { ConfigureVisuals(); if (focusPending) QueueFocus(); };
        Loaded += (_, _) => { ConfigureVisuals(); if (focusPending) QueueFocus(); };
        Code.DefaultColorsChanged += (_, _) => ConfigureVisuals();
    }

    public Editor Engine => Code.Editor;
    public string Text => Engine.GetText(Engine.Length + 1).TrimEnd('\0');
    public string SelectedText => Engine.GetSelText().TrimEnd('\0');
    private bool focusPending;
    public void FocusEditor()
    {
        focusPending = true;
        QueueFocus();
    }

    private void QueueFocus()
    {
        if (!Code.IsLoaded) return;
        Code.DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, async () =>
        {
            if (!focusPending || !Code.IsLoaded || Code.XamlRoot is null) return;
            ConfigureVisuals();
            focusPending = false;
            // Native Scintilla must receive real XAML keyboard focus. Focusing
            // only its containing UserControl can leave a new tab inert.
            Code.ApplyTemplate();
            Diagnostics.Write($"Focus request: editor size {Code.ActualWidth} x {Code.ActualHeight}, loaded={Code.IsLoaded}");
            var inner = FindInnerEditor(Code);
            if (inner is not null)
            {
                inner.IsTabStop = true;
                var result = await Microsoft.UI.Xaml.Input.FocusManager.TryFocusAsync(inner, FocusState.Programmatic);
                Diagnostics.Write($"Inner focus result: {result.Succeeded}; native focused={Engine.Focus}; XAML focus={Microsoft.UI.Xaml.Input.FocusManager.GetFocusedElement(Code.XamlRoot)?.GetType().FullName}");
            }
            else { var result=Code.Focus(FocusState.Programmatic); Diagnostics.Write($"Outer focus result: {result}; inner template not found"); }
            // Let the XAML focus events notify Scintilla; forcing its native focus
            // independently can activate services unavailable in unpackaged apps.
        });
    }

    private static EditorBaseControl? FindInnerEditor(DependencyObject root)
    {
        if (root is EditorBaseControl editor) return editor;
        for (int i = 0; i < VisualTreeHelper.GetChildrenCount(root); i++)
            if (FindInnerEditor(VisualTreeHelper.GetChild(root, i)) is { } found) return found;
        return null;
    }

    private void ConfigureVisuals()
    {
        Engine.CaretLineVisible = false;
        Engine.CaretLineVisibleAlways = false;
        Engine.CaretLineFrame = 0;
        Engine.EndAtLastLine = true;
    }

    public void Initialize(string text, string language)
    {
        Code.HighlightingLanguage = language;
        var e = Engine;
        e.SetText(text);
        // Preserve the original line-ending style when the user inserts a new line.
        e.EOLMode = text.Contains("\r\n", StringComparison.Ordinal) ? EndOfLine.CrLf : text.Contains("\n", StringComparison.Ordinal) ? EndOfLine.Lf : text.Contains("\r", StringComparison.Ordinal) ? EndOfLine.Cr : EndOfLine.CrLf;
        e.EmptyUndoBuffer();
        e.SetSavePoint();
        e.MultipleSelection = true;
        e.AdditionalSelectionTyping = true;
        e.MultiPaste = MultiPaste.Each;
        e.VirtualSpaceOptions = VirtualSpace.RectangularSelection;
        e.TabWidth = 4;
        e.Indent = 4;
        e.UseTabs = false;
        e.ReadOnly = false;
        ConfigureVisuals();
        e.SetMarginTypeN(0, MarginType.Number);
        e.SetMarginWidthN(0, e.TextWidth(33, " 99999 "));
        e.IndicSetStyle(8, IndicatorStyle.RoundBox);
        e.IndicSetFore(8, 0x3cb6e8);
        e.IndicSetUnder(8, true);
    }

    public void SetLanguage(string language) => Code.HighlightingLanguage = language;
    public static long ByteLength(string text) => Encoding.UTF8.GetByteCount(text);

    public List<(long Start, long End)> Matches(string value, bool matchCase = false, bool wholeWord = false, int limit = 10000)
    {
        var matches = new List<(long, long)>();
        if (string.IsNullOrEmpty(value)) return matches;
        var e = Engine;
        var flags = FindOption.None;
        if (matchCase) flags |= FindOption.MatchCase;
        if (wholeWord) flags |= FindOption.WholeWord;
        e.SearchFlags = flags;
        long pos = 0, max = e.Length, bytes = ByteLength(value);
        while (pos < max && matches.Count < limit)
        {
            e.SetTargetRange(pos, max);
            var found = e.SearchInTarget(bytes, value);
            if (found < 0) break;
            long end = e.TargetEnd;
            if (end <= found) break;
            matches.Add((found, end));
            pos = end;
        }
        return matches;
    }

    public void HighlightMatches(IReadOnlyList<(long Start, long End)> matches)
    {
        var e = Engine;
        e.IndicatorCurrent = 8;
        e.IndicatorClearRange(0, e.Length);
        foreach (var match in matches) e.IndicatorFillRange(match.Start, match.End - match.Start);
    }
}





