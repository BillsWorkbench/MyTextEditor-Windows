using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Input;
using Windows.UI.Core;
using Microsoft.UI.Xaml.Media;

using Microsoft.Windows.Storage.Pickers;
using Windows.System;
using WinUIEditor;
using System.Text;
using Microsoft.UI;

namespace MyTextEditor;

internal sealed partial class MainWindow : Window
{
    private readonly TabView tabs = new() { IsAddTabButtonVisible = true, TabWidthMode = TabViewWidthMode.SizeToContent };
    private readonly TextBlock status = new() { Text = "Ready", Padding = new Thickness(12, 6, 12, 6), TextTrimming = TextTrimming.CharacterEllipsis };
    private readonly Grid layout = new();
    private readonly Grid workspace = new();
    private readonly Grid activeEditorHost = new();
    private readonly ColumnDefinition treeColumn = new() { Width = new GridLength(255) };
    private readonly TreeView tree = new() { SelectionMode = TreeViewSelectionMode.Single };
    private readonly TextBlock folderLabel = new() { Text = "No folder selected", TextTrimming = TextTrimming.CharacterEllipsis };
    private readonly TextBox filter = new() { PlaceholderText = "Filter files" };
    private readonly StackPanel searchPanel = new() { Orientation = Orientation.Horizontal, Spacing = 6, Padding = new Thickness(8), Visibility = Visibility.Collapsed };
    private readonly TextBox findBox = new() { PlaceholderText = "Find", Width = 170 };
    private readonly TextBox replaceBox = new() { PlaceholderText = "Replace", Width = 170 };
    private readonly CheckBox matchCase = new() { Content = "Aa" };
    private readonly CheckBox wholeWord = new() { Content = "Word" };
    private readonly TextBlock matchCount = new() { VerticalAlignment = VerticalAlignment.Center };
    private readonly Dictionary<TabViewItem, Document> docs = new();
    private readonly DispatcherTimer highlightTimer = new() { Interval = TimeSpan.FromMilliseconds(180) };
    private string? rootFolder;
    private bool pinnedFolder, allowWindowClose, windowCloseBusy, treeVisible = true, updatingHighlights;
    private readonly List<Window> auxiliaryWindows = new();

    private sealed class Document
    {
        public required TabViewItem Tab { get; init; }
        public required EditorSurface Surface { get; init; }
        public required Grid Content { get; init; }
        public required ColumnDefinition PreviewColumn { get; init; }
        public required ScrollViewer Preview { get; init; }
        public required Canvas MatchMap { get; init; }
        public string? Path { get; set; }
        public Encoding Encoding { get; set; } = new UTF8Encoding(false);
        public CancellationTokenSource? Coloring;
        public Task ColorTask = Task.CompletedTask;
        public bool Pinned { get; set; }
        public bool PreviewVisible { get; set; }
        public string DisplayName => Path is null ? "Untitled" : System.IO.Path.GetFileName(Path);
        public bool Dirty => Surface.Engine.Modify;
        public string Language { get; set; } = "plaintext";
        public List<(long Start, long End)> Matches { get; set; } = new();
    }
    private Document? Active => tabs.SelectedItem is TabViewItem item && docs.TryGetValue(item, out var doc) ? doc : null;
    private Editor? E => Active?.Surface.Engine;

    private static readonly VirtualKeyModifiers CtrlShift = VirtualKeyModifiers.Control | VirtualKeyModifiers.Shift;

    public MainWindow()
    {
        Title = "MyTextEditor";
        AppWindow.Resize(new Windows.Graphics.SizeInt32(1200, 800));
        layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        layout.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        workspace.ColumnDefinitions.Add(treeColumn);
        workspace.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var menu = BuildMenu();
        searchPanel.Children.Add(findBox); searchPanel.Children.Add(Button("Previous", () => FindNext(true))); searchPanel.Children.Add(Button("Next", () => FindNext(false)));
        searchPanel.Children.Add(replaceBox); searchPanel.Children.Add(Button("Replace", ReplaceOne)); searchPanel.Children.Add(Button("All", ReplaceAll));
        searchPanel.Children.Add(matchCase); searchPanel.Children.Add(wholeWord); searchPanel.Children.Add(matchCount); searchPanel.Children.Add(Button("×", () => { searchPanel.Visibility = Visibility.Collapsed; QueueHighlights(); }));
        var sidebar = new Grid { Padding = new Thickness(8), RowSpacing = 7 };
        sidebar.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto }); sidebar.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        sidebar.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto }); sidebar.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 5 };
        buttons.Children.Add(AsyncButton("Folder…", OpenFolderAsync)); buttons.Children.Add(Button("Refresh", () => RefreshTree()));
        Grid.SetRow(folderLabel, 0); Grid.SetRow(buttons, 1); Grid.SetRow(filter, 2); Grid.SetRow(tree, 3);
        sidebar.Children.Add(folderLabel); sidebar.Children.Add(buttons); sidebar.Children.Add(filter); sidebar.Children.Add(tree);
        // TabView is the tab strip; an independent host gives the active native
        // editor a stable, fully stretched visual tree and keyboard focus.
        var editorArea = new Grid();
        editorArea.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        editorArea.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        tabs.Height = 48;
        Grid.SetRow(activeEditorHost, 1);
        editorArea.Children.Add(tabs); editorArea.Children.Add(activeEditorHost);
        Grid.SetColumn(sidebar, 0); Grid.SetColumn(editorArea, 1);
        workspace.Children.Add(sidebar); workspace.Children.Add(editorArea);
        Grid.SetRow(menu, 0); Grid.SetRow(searchPanel, 1); Grid.SetRow(workspace, 2); Grid.SetRow(status, 3);
        layout.Children.Add(menu); layout.Children.Add(searchPanel); layout.Children.Add(workspace); layout.Children.Add(status); Content = layout;
        tabs.AddTabButtonClick += (_, _) => AddDocument();
        tabs.TabCloseRequested += async (_, e) => { if (docs.TryGetValue(e.Tab, out var doc)) await SafeAsync(() => CloseAsync(doc)); };
        tabs.SelectionChanged += (_, _) => ActivateSelectedTab();
        tree.Expanding += (_, e) => PopulateNode(e.Node);
        tree.SelectionChanged += async (_, _) =>
        {
            if (tree.SelectedNode is { Content: FileNode { Directory: false } info })
                await SafeAsync(() => OpenPathAsync(info.Path));
        };
        tree.ItemInvoked += async (_, e) =>
        {
            if (e.InvokedItem is TreeViewNode { Content: MoreFiles page } more)
            { ShowMore(more, page); return; }
            if (e.InvokedItem is TreeViewNode { Content: FileNode { Directory: false } info })
                await SafeAsync(() => OpenPathAsync(info.Path));
        };
        layout.PreviewKeyDown += (_, e) =>
        {
            if (e.Key == VirtualKey.L &&
                (InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Control) & CoreVirtualKeyStates.Down) != 0 &&
                (InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Shift) & CoreVirtualKeyStates.Down) != 0 &&
                Active is not null)
            {
                e.Handled = true;
                SelectMatches();
            }
        };
        tree.RightTapped += (_, e) => {
            DependencyObject? target=e.OriginalSource as DependencyObject;
            while(target is not null && target is not TreeViewItem)target=VisualTreeHelper.GetParent(target);
            if(target is TreeViewItem item && tree.NodeFromContainer(item) is {Content:FileNode info} node){
                FileMenu(info).ShowAt(tree,e.GetPosition(tree));e.Handled=true;
            }
        };
        filter.TextChanged += (_, _) => RefreshTree(true);
        Closed += (_, _) => CancelScan();
        findBox.TextChanged += (_, _) => QueueHighlights(); matchCase.Checked += (_, _) => QueueHighlights(); matchCase.Unchecked += (_, _) => QueueHighlights(); wholeWord.Checked += (_, _) => QueueHighlights(); wholeWord.Unchecked += (_, _) => QueueHighlights();
        findBox.KeyDown += (_, e) => { if (e.Key == VirtualKey.Enter) { FindNext(false); e.Handled = true; } };
        highlightTimer.Tick += (_, _) => { highlightTimer.Stop(); UpdateHighlights(); };
        AppWindow.Closing += async (_, e) =>
        {
            if (allowWindowClose || docs.Values.All(d => !d.Dirty)) return;
            e.Cancel = true; if (windowCloseBusy) return; windowCloseBusy = true;
            try { foreach (var doc in docs.Values.ToArray()) if (doc.Dirty && !await ConfirmCloseAsync(doc)) return; allowWindowClose = true; Close(); }
            finally { windowCloseBusy = false; }
        };
        AddDocument();
    }

    private static Button Button(string text, Action action) { var b = new Button { Content = text }; b.Click += (_, _) => action(); return b; }
    private Button AsyncButton(string label, Func<Task> action) { var b = new Button { Content = label }; b.Click += async (_, _) => await SafeAsync(action); return b; }
    private MenuFlyoutItem Item(string text, Action action, VirtualKey? key = null, VirtualKeyModifiers modifiers = VirtualKeyModifiers.Control) => ItemAsync(text, () => { action(); return Task.CompletedTask; }, key, modifiers);
    private MenuFlyoutItem ItemAsync(string text, Func<Task> action, VirtualKey? key = null, VirtualKeyModifiers modifiers = VirtualKeyModifiers.Control)
    {
        var item = new MenuFlyoutItem { Text = text };
        if (key.HasValue) item.KeyboardAccelerators.Add(new KeyboardAccelerator { Key = key.Value, Modifiers = modifiers });
        item.Click += async (_, _) => await SafeAsync(action); return item;
    }
    private MenuBarItem Menu(string title, params MenuFlyoutItemBase[] items) { var result = new MenuBarItem { Title = title }; foreach (var item in items) result.Items.Add(item); return result; }
    private MenuBar BuildMenu()
    {
        var bar = new MenuBar();
        bar.Items.Add(Menu("File", Item("New", () => AddDocument(), VirtualKey.N), ItemAsync("Open…", OpenAsync, VirtualKey.O), ItemAsync("Open Folder…", OpenFolderAsync, VirtualKey.O, CtrlShift),
            Item("Follow Current File's Folder", () => { pinnedFolder = false; FollowDocument(); }), new MenuFlyoutSeparator(),
            ItemAsync("Save", () => Active is { } d ? SaveAsync(d) : Task.CompletedTask, VirtualKey.S), ItemAsync("Save As…", () => Active is { } d ? SaveAsync(d, true) : Task.CompletedTask, VirtualKey.S, CtrlShift),
            ItemAsync("Save All", SaveAllAsync), new MenuFlyoutSeparator(), ItemAsync("Close Tab", () => Active is { } d ? CloseAsync(d) : Task.CompletedTask, VirtualKey.W), ItemAsync("Close All Unpinned", () => CloseManyAsync(null), VirtualKey.W, CtrlShift)));
        bar.Items.Add(Menu("Edit", Item("Undo", () => E?.Undo(), VirtualKey.Z), Item("Redo", () => E?.Redo(), VirtualKey.Y), Item("Cut", () => E?.Cut(), VirtualKey.X), Item("Copy", () => E?.Copy(), VirtualKey.C), Item("Paste Plain Text", () => E?.Paste(), VirtualKey.V), Item("Select All", () => E?.SelectAll(), VirtualKey.A),
            new MenuFlyoutSeparator(), Item("Find / Replace", ShowFind, VirtualKey.F), Item("Find Next", () => FindNext(false), VirtualKey.F3, VirtualKeyModifiers.None), ItemAsync("Find in Folder…", FindInFolderAsync, VirtualKey.F, CtrlShift), ItemAsync("Replace in Folder…", ReplaceInFolderAsync),
            Item("Select All Matches", SelectMatches, VirtualKey.L, CtrlShift), Item("Add Next Match", AddNextMatch, VirtualKey.D), ItemAsync("Compare Files…", CompareAsync)));
        bar.Items.Add(Menu("Code", Item("Indent Lines", () => Indent(4)), Item("Outdent Lines", () => Indent(-4)), Item("Toggle Comment", ToggleComment, (VirtualKey)191), Item("Go to Matching Bracket", GoToBracket),
            Item("Column Selection", () => { if (E is { } e) e.SelectionMode = e.SelectionMode == WinUIEditor.SelectionMode.Rectangle ? WinUIEditor.SelectionMode.Stream : WinUIEditor.SelectionMode.Rectangle; }), Item("Single Cursor", () => { if (E is { } e) { e.SelectionMode = WinUIEditor.SelectionMode.Stream; e.SetEmptySelection(e.CurrentPos); } }, VirtualKey.Escape, VirtualKeyModifiers.None),
            Item("Insert Date / Time", () => E?.ReplaceSel(DateTime.Now.ToString("yyyy-MM-dd HH:mm")))));
        var languages = new MenuFlyoutSubItem { Text = "Syntax Language" };
        foreach (var choice in new[] { ("Plain text","plaintext"),("C / C++","cpp"),("C#","csharp"),("JavaScript / TypeScript","javascript"),("JSON","json"),("HTML","html"),("XML","xml"),("YAML","yaml"),("PowerShell","powershell"),("PHP","php"),("Python","python"),("Markdown","markdown"),("Swift","swift") })
            languages.Items.Add(Item(choice.Item1, () => { if (Active is { } d) SetLanguage(d, choice.Item2); }));
        bar.Items.Add(Menu("View", Item("Folder Tree", ToggleTree, VirtualKey.B), Item("Markdown Preview", TogglePreview, VirtualKey.V, CtrlShift), languages, Item("Line Numbers", () => { if (E is { } e) e.SetMarginWidthN(0, e.GetMarginWidthN(0) > 0 ? 0 : e.TextWidth(33," 99999 ")); }),
            Item("Zoom In", () => { if (E is { } e) e.Zoom++; }), Item("Zoom Out", () => { if (E is { } e) e.Zoom--; }), Item("Reset Zoom", () => { if (E is { } e) e.Zoom = 0; })));
        return bar;
    }
    private async Task SafeAsync(Func<Task> action) { try { await action(); } catch (Exception ex) { Diagnostics.Write(ex.ToString()); await ErrorAsync("MyTextEditor", ex.Message); } }
    private async Task ErrorAsync(string title,string message) => await new ContentDialog{XamlRoot=layout.XamlRoot,Title=title,Content=message,CloseButtonText="OK"}.ShowAsync();
    private async Task<string?> AskAsync(string title,string value)
    {
        var box=new TextBox{Text=value}; var d=new ContentDialog{XamlRoot=layout.XamlRoot,Title=title,Content=box,PrimaryButtonText="OK",CloseButtonText="Cancel",DefaultButton=ContentDialogButton.Primary};
        return await d.ShowAsync()==ContentDialogResult.Primary?box.Text:null;
    }
    private async Task<bool> ConfirmAsync(string title,string text) => await new ContentDialog{XamlRoot=layout.XamlRoot,Title=title,Content=text,PrimaryButtonText="Continue",CloseButtonText="Cancel",DefaultButton=ContentDialogButton.Close}.ShowAsync()==ContentDialogResult.Primary;
}






