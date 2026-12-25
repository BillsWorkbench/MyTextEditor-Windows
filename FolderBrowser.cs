using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.Windows.Storage.Pickers;
using System.Text;

namespace MyTextEditor;
internal sealed partial class MainWindow
{
    private sealed record FileNode(string Path,bool Directory)
    {
        public override string ToString()=>(Directory?"▸ ":"")+System.IO.Path.GetFileName(Path.TrimEnd(System.IO.Path.DirectorySeparatorChar));
    }
    private void ToggleTree(){treeVisible=!treeVisible;treeColumn.Width=new GridLength(treeVisible?255:0);}
    private async Task OpenFolderAsync(){var picker=new FolderPicker(AppWindow.Id);var result=await picker.PickSingleFolderAsync();if(result is null)return;pinnedFolder=true;SetRoot(result.Path);}
    private void FollowDocument(){if(!pinnedFolder&&Active?.Path is{} path&&Path.GetDirectoryName(path)is{} folder&&folder!=rootFolder)SetRoot(folder);}
    private void SetRoot(string folder){rootFolder=folder;folderLabel.Text=folder;RefreshTree();}
    private CancellationTokenSource treeScan = new();
    private Task rootLoad = Task.CompletedTask;
    private const int PageSize = 100;
    private sealed record MoreFiles(List<FileNode> Entries, int Offset, CancellationToken Token)
    {
        public override string ToString() => $"Show more ({Entries.Count - Offset:N0} remaining)";
    }

    private void CancelScan()
    {
        treeScan.Cancel();
        treeScan.Dispose();
    }

    private void RefreshTree(bool debounce = false)
    {
        CancelScan();
        treeScan = new();
        if (rootFolder is null) return;
        rootLoad = LoadFolderAsync(rootFolder, null, filter.Text.Trim(), treeScan.Token, debounce);
    }

    private static List<FileNode> Entries(string folder, string pattern, CancellationToken token)
    {
        var entries = new List<FileNode>();
        var options = new EnumerationOptions {
            AttributesToSkip = FileAttributes.Hidden | FileAttributes.System,
            IgnoreInaccessible = false,
            RecurseSubdirectories = false
        };
        foreach (var item in new DirectoryInfo(folder).EnumerateFileSystemInfos("*", options))
        {
            token.ThrowIfCancellationRequested();
            bool directory = item is DirectoryInfo;
            if (directory && item.Attributes.HasFlag(FileAttributes.ReparsePoint)) continue;
            if (!directory && !item.Name.Contains(pattern, StringComparison.OrdinalIgnoreCase)) continue;
            entries.Add(new(item.FullName, directory));
        }
        return entries.OrderByDescending(x => x.Directory)
            .ThenBy(x => Path.GetFileName(x.Path), StringComparer.OrdinalIgnoreCase).ToList();
    }

    private void AddPage(TreeViewNode? parent, MoreFiles page)
    {
        if (page.Token.IsCancellationRequested) return;
        var nodes = parent?.Children ?? tree.RootNodes;
        int end = Math.Min(page.Offset + PageSize, page.Entries.Count);
        for (int i = page.Offset; i < end; i++)
        {
            var item = page.Entries[i];
            nodes.Add(new TreeViewNode { Content = item, HasUnrealizedChildren = item.Directory });
        }
        if (end < page.Entries.Count)
            nodes.Add(new TreeViewNode { Content = page with { Offset = end } });
    }

    private void ShowMore(TreeViewNode node, MoreFiles page)
    {
        if (page.Token.IsCancellationRequested) return;
        var parent = tree.RootNodes.Contains(node) ? null : node.Parent;
        var nodes = parent?.Children ?? tree.RootNodes;
        if (nodes.Remove(node)) AddPage(parent, page);
    }

    private async Task LoadFolderAsync(string folder, TreeViewNode? parent, string pattern,
        CancellationToken token, bool debounce)
    {
        try
        {
            if (debounce) await Task.Delay(200, token);
            token.ThrowIfCancellationRequested();
            var nodes = parent?.Children ?? tree.RootNodes;
            nodes.Clear();
            nodes.Add(new TreeViewNode { Content = "Loading…" });
            if (parent != null) parent.HasUnrealizedChildren = false;
            var entries = await Task.Run(() => Entries(folder, pattern, token), token);
            token.ThrowIfCancellationRequested();
            nodes.Clear();
            AddPage(parent, new MoreFiles(entries, 0, token));
            if (entries.Count == 0)
                nodes.Add(new TreeViewNode { Content = pattern.Length == 0 ? "Empty folder" : "No matching files" });
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { }
        catch (Exception ex)
        {
            if (token.IsCancellationRequested) return;
            Diagnostics.Write($"Folder load: {ex}");
            var nodes = parent?.Children ?? tree.RootNodes;
            nodes.Clear();
            nodes.Add(new TreeViewNode { Content = "Unable to load folder. Try Refresh." });
        }
    }

    private void PopulateNode(TreeViewNode node)
    {
        if (node.HasUnrealizedChildren && node.Content is FileNode { Directory: true } info)
            _ = LoadFolderAsync(info.Path, node, filter.Text.Trim(), treeScan.Token, false);
    }

    private MenuFlyout FileMenu(FileNode info)
    {
        var menu=new MenuFlyout();string folder=info.Directory?info.Path:Path.GetDirectoryName(info.Path)!;
        menu.Items.Add(ItemAsync("New Text File…",async()=>{var name=await AskAsync("New text file","Untitled.txt");if(!ValidName(name))return;var path=Path.Combine(folder,name!);using(File.Open(path,FileMode.CreateNew)){}RefreshTree();await OpenPathAsync(path);}));
        menu.Items.Add(ItemAsync("New Folder…",async()=>{var name=await AskAsync("New folder","New Folder");if(!ValidName(name))return;Directory.CreateDirectory(Path.Combine(folder,name!));RefreshTree();}));
        menu.Items.Add(ItemAsync("Rename…",async()=>{
            if(info.Directory&&docs.Values.Any(d=>d.Path?.StartsWith(info.Path+Path.DirectorySeparatorChar,StringComparison.OrdinalIgnoreCase)==true)){await ErrorAsync("Folder is open","Close its documents before renaming.");return;}
            var name=await AskAsync("Rename",Path.GetFileName(info.Path));if(!ValidName(name))return;var target=Path.Combine(Path.GetDirectoryName(info.Path)!,name!);
            if(info.Directory)Directory.Move(info.Path,target);else File.Move(info.Path,target);
            foreach(var doc in docs.Values.Where(d=>string.Equals(d.Path,info.Path,StringComparison.OrdinalIgnoreCase))){doc.Path=target;UpdateHeader(doc);}RefreshTree();
        }));
        if(!info.Directory)menu.Items.Add(ItemAsync("Duplicate…",async()=>{var name=await AskAsync("Duplicate file",Path.GetFileNameWithoutExtension(info.Path)+" copy"+Path.GetExtension(info.Path));if(!ValidName(name))return;File.Copy(info.Path,Path.Combine(folder,name!));RefreshTree();}));
        menu.Items.Add(ItemAsync("Move to Recycle Bin",async()=>{
            if(docs.Values.Any(d=>string.Equals(d.Path,info.Path,StringComparison.OrdinalIgnoreCase)||info.Directory&&d.Path?.StartsWith(info.Path+Path.DirectorySeparatorChar,StringComparison.OrdinalIgnoreCase)==true)){await ErrorAsync("File is open","Close the document before removing it.");return;}
            if(!await ConfirmAsync("Move to Recycle Bin?",info.Path))return;
            if(info.Directory)Microsoft.VisualBasic.FileIO.FileSystem.DeleteDirectory(info.Path,Microsoft.VisualBasic.FileIO.UIOption.OnlyErrorDialogs,Microsoft.VisualBasic.FileIO.RecycleOption.SendToRecycleBin);
            else Microsoft.VisualBasic.FileIO.FileSystem.DeleteFile(info.Path,Microsoft.VisualBasic.FileIO.UIOption.OnlyErrorDialogs,Microsoft.VisualBasic.FileIO.RecycleOption.SendToRecycleBin);RefreshTree();
        }));
        return menu;
    }
    private static bool ValidName(string? name)=>!string.IsNullOrWhiteSpace(name)&&name!="."&&name!=".."&&name.IndexOfAny(Path.GetInvalidFileNameChars())<0&&Path.GetFileName(name)==name;
    private async Task FindInFolderAsync()
    {
        if(rootFolder is null){await OpenFolderAsync();if(rootFolder is null)return;}
        var query=await AskAsync("Find in folder",findBox.Text);if(string.IsNullOrEmpty(query))return;
        string folder=rootFolder;status.Text="Searching folder…";var results=await Task.Run(()=>SearchFolder(folder,query));
        if(results.Count==0){await ErrorAsync("Find in Folder","No matches found.");return;}
        var list=new ListView{Height=460,Width=650,ItemsSource=results,IsItemClickEnabled=true,SelectionMode=ListViewSelectionMode.None};
        var dialog=new ContentDialog{XamlRoot=layout.XamlRoot,Title=$"Find results ({results.Count:N0})",Content=list,CloseButtonText="Close"};
        list.ItemClick+=async(_,e)=>{if(e.ClickedItem is SearchHit hit){dialog.Hide();await OpenPathAsync(hit.Path);if(Active is{} doc){doc.Surface.Engine.GotoLine(hit.Line-1);doc.Surface.FocusEditor();}}};
        await dialog.ShowAsync();RefreshStatus();
    }
    private sealed record SearchHit(string Path,int Line,string Text){public override string ToString()=>$"{System.IO.Path.GetFileName(Path)}:{Line}  {Text.Trim()}";}
    private static List<SearchHit> SearchFolder(string folder,string query)
    {
        var results=new List<SearchHit>();var opts=new EnumerationOptions{RecurseSubdirectories=true,IgnoreInaccessible=true,AttributesToSkip=FileAttributes.Hidden|FileAttributes.System|FileAttributes.ReparsePoint};
        foreach(var path in Directory.EnumerateFiles(folder,"*",opts))
        {
            try{if(new FileInfo(path).Length>16*1024*1024)continue;int line=0;foreach(var text in File.ReadLines(path,new UTF8Encoding(false,true))){line++;if(text.Contains('\0'))break;if(text.Contains(query,StringComparison.OrdinalIgnoreCase)){results.Add(new(path,line,text.Length>180?text[..180]:text));if(results.Count>=5000)return results;}}}catch(IOException){}catch(UnauthorizedAccessException){}catch(DecoderFallbackException){}
        }return results;
    }
}

