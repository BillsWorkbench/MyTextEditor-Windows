using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Microsoft.Windows.Storage.Pickers;
using System.Text;

namespace MyTextEditor;

internal sealed partial class MainWindow
{
    private void AddDocument(string? path=null,string text="",Encoding? encoding=null)
    {
        if(path is not null && docs.Values.FirstOrDefault(d=>string.Equals(d.Path,path,StringComparison.OrdinalIgnoreCase)) is{} old){tabs.SelectedItem=old.Tab;old.Surface.FocusEditor();return;}
        var surface=new EditorSurface();
        var content=new Grid();
        content.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(1,GridUnitType.Star)});
        content.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(7)});
        var previewColumn=new ColumnDefinition{Width=new GridLength(0)};content.ColumnDefinitions.Add(previewColumn);
        var preview=new ScrollViewer{Visibility=Visibility.Collapsed,Padding=new Thickness(16),VerticalScrollBarVisibility=ScrollBarVisibility.Auto};
        var map=new Canvas{Width=7,IsHitTestVisible=false};
        Grid.SetColumn(surface,0);Grid.SetColumn(map,1);Grid.SetColumn(preview,2);content.Children.Add(surface);content.Children.Add(map);content.Children.Add(preview);
        var tab=new TabViewItem();
        var doc=new Document{Tab=tab,Surface=surface,Content=content,PreviewColumn=previewColumn,Preview=preview,MatchMap=map,Path=path,Encoding=encoding??new UTF8Encoding(false),Language=DetectLanguage(path)};
        surface.Initialize(text,BuiltInLanguage(doc.Language));
        docs.Add(tab,doc);tab.ContextFlyout=TabMenu(doc);var eng=surface.Engine;
        eng.SavePointLeft+=(_,_)=>{UpdateHeader(doc);RefreshStatus();};eng.SavePointReached+=(_,_)=>{UpdateHeader(doc);RefreshStatus();};
        eng.Modified+=(_,change)=>{ if((change.ModificationType & 3)!=0) ScheduleColor(doc,120); };
        eng.UpdateUI+=(_,args)=>{if(Active!=doc)return;RefreshStatus();if(!updatingHighlights&&(args.Updated&3)!=0)QueueHighlights();};
        map.SizeChanged+=(_,_)=>DrawMatchMap(doc);
        UpdateHeader(doc);tabs.TabItems.Add(tab);tabs.SelectedItem=tab;ActivateSelectedTab();
        surface.DispatcherQueue.TryEnqueue(()=>surface.FocusEditor()); ScheduleColor(doc,0);RefreshStatus();
    }
    private void ActivateSelectedTab()
    {
        if (Active is not { } doc)
        {
            activeEditorHost.Children.Clear();
            return;
        }
        if (activeEditorHost.Children.Count != 1 || activeEditorHost.Children[0] != doc.Content)
        {
            activeEditorHost.Children.Clear();
            activeEditorHost.Children.Add(doc.Content);
        }
        FollowDocument();
        RefreshStatus();
        QueueHighlights();
        doc.Surface.FocusEditor();
    }
    private void UpdateHeader(Document doc){doc.Tab.Header=(doc.Pinned?"📌 ":"")+doc.DisplayName+(doc.Dirty?" •":"");doc.Tab.IsClosable=!doc.Pinned;}
    private void RefreshStatus()
    {
        if(Active is not{} doc){status.Text="Ready";return;}var e=doc.Surface.Engine;long pos=e.CurrentPos;
        status.Text=$"Ln {e.LineFromPosition(pos)+1}, Col {e.GetColumn(pos)+1}   |   {e.LineCount:N0} lines   |   {e.Length:N0} bytes   |   {doc.Language}   |   {doc.DisplayName}";Title=$"{doc.DisplayName} — MyTextEditor";
    }
    private MenuFlyout TabMenu(Document doc)
    {
        var menu=new MenuFlyout();menu.Items.Add(Item("Pin / Unpin",()=>{doc.Pinned=!doc.Pinned;UpdateHeader(doc);}));
        menu.Items.Add(Item("Duplicate",()=>AddDocument(text:doc.Surface.Text)));
        menu.Items.Add(ItemAsync("Close Others",()=>CloseManyAsync(doc)));menu.Items.Add(ItemAsync("Close",()=>CloseAsync(doc)));
        menu.Items.Add(ItemAsync("Revert to Saved",async()=>{if(doc.Path is null||!await ConfirmAsync("Revert to saved file?","This discards unsaved changes."))return;var data=await ReadFileAsync(doc.Path);if(data is null)return;doc.Surface.Engine.SetText(data.Value.Text);doc.Surface.Engine.EmptyUndoBuffer();doc.Surface.Engine.SetSavePoint();doc.Encoding=data.Value.Encoding;}));
        return menu;
    }
    private static async Task<(string Text,Encoding Encoding)?> ReadFileAsync(string path)
    {
        try{
            var bytes=await File.ReadAllBytesAsync(path); Encoding enc=new UTF8Encoding(false,true);int skip=0;
            if(bytes.AsSpan().StartsWith(new byte[]{0xff,0xfe,0,0})){enc=new UTF32Encoding(false,true,true);skip=4;}
            else if(bytes.AsSpan().StartsWith(new byte[]{0,0,0xfe,0xff})){enc=new UTF32Encoding(true,true,true);skip=4;}
            else if(bytes.AsSpan().StartsWith(new byte[]{0xef,0xbb,0xbf})){enc=new UTF8Encoding(true,true);skip=3;}
            else if(bytes.AsSpan().StartsWith(new byte[]{0xff,0xfe})){enc=new UnicodeEncoding(false,true,true);skip=2;}
            else if(bytes.AsSpan().StartsWith(new byte[]{0xfe,0xff})){enc=new UnicodeEncoding(true,true,true);skip=2;}
            var text=enc.GetString(bytes,skip,bytes.Length-skip);return text.Contains('\0')?null:(text,enc);
        }catch(IOException){}catch(UnauthorizedAccessException){}catch(DecoderFallbackException){}return null;
    }
    private readonly HashSet<string> openingPaths = new(StringComparer.OrdinalIgnoreCase);
    private async Task OpenPathAsync(string path)
    {
        if(docs.Values.FirstOrDefault(d=>string.Equals(d.Path,path,StringComparison.OrdinalIgnoreCase)) is{} old){tabs.SelectedItem=old.Tab;old.Surface.FocusEditor();return;}
        if (!openingPaths.Add(path)) return;
        try { var data=await ReadFileAsync(path);if(data is{} value)AddDocument(path,value.Text,value.Encoding); }
        finally { openingPaths.Remove(path); }
    }
    private async Task OpenAsync(){var picker=new FileOpenPicker(AppWindow.Id);foreach(var file in await picker.PickMultipleFilesAsync())await OpenPathAsync(file.Path);}
    private async Task SaveAsync(Document doc,bool saveAs=false)
    {
        try{
            var path=doc.Path;
            if(path is null||saveAs){var picker=new FileSavePicker(AppWindow.Id){SuggestedFileName=doc.Path is null?"Untitled.txt":doc.DisplayName,ShowOverwritePrompt=true};if(doc.Path is null)picker.DefaultFileExtension=".txt";var result=await picker.PickSaveFileAsync();if(result is null)return;path=result.Path;
                if(docs.Values.Any(d=>d!=doc&&string.Equals(d.Path,path,StringComparison.OrdinalIgnoreCase))){await ErrorAsync("Already open","That file is already open in another tab.");return;}}
            await File.WriteAllTextAsync(path,doc.Surface.Text,doc.Encoding);doc.Path=path;doc.Surface.Engine.SetSavePoint();SetLanguage(doc,DetectLanguage(path));UpdateHeader(doc);FollowDocument();RefreshStatus();RefreshTree();
        }catch(Exception ex){Diagnostics.Write($"Save failed: {ex}");await ErrorAsync("Save failed",ex.Message);}
    }
    private async Task SaveAllAsync(){foreach(var doc in docs.Values.ToArray())if(doc.Dirty)await SaveAsync(doc);}
    private async Task<bool> ConfirmCloseAsync(Document doc)
    {
        if(!doc.Dirty)return true;var dialog=new ContentDialog{XamlRoot=layout.XamlRoot,Title=$"Save changes to {doc.DisplayName}?",Content="Your unsaved changes will be lost if you discard them.",PrimaryButtonText="Save",SecondaryButtonText="Discard",CloseButtonText="Cancel",DefaultButton=ContentDialogButton.Primary};
        var result=await dialog.ShowAsync();if(result==ContentDialogResult.Secondary)return true;if(result!=ContentDialogResult.Primary)return false;await SaveAsync(doc);return !doc.Dirty;
    }
    private async Task CloseAsync(Document doc){if(!await ConfirmCloseAsync(doc))return;doc.Coloring?.Cancel(); docs.Remove(doc.Tab);tabs.TabItems.Remove(doc.Tab);if(docs.Count==0)AddDocument();RefreshStatus();}
    private async Task CloseManyAsync(Document? keep)
    {
        foreach(var doc in docs.Values.ToArray())if(doc!=keep&&!doc.Pinned){if(!await ConfirmCloseAsync(doc))break;doc.Coloring?.Cancel(); docs.Remove(doc.Tab);tabs.TabItems.Remove(doc.Tab);}if(docs.Count==0)AddDocument();
    }
    private async Task CompareAsync()
    {
        var picker=new FileOpenPicker(AppWindow.Id);var result=await picker.PickMultipleFilesAsync();if(result.Count!=2){if(result.Count>0)await ErrorAsync("Compare Files","Select exactly two files.");return;}
        var left=await ReadFileAsync(result[0].Path);var right=await ReadFileAsync(result[1].Path);if(left is null||right is null)return;
        var compare=new CompareWindow(result[0].Path,left.Value.Text,result[1].Path,right.Value.Text);auxiliaryWindows.Add(compare);compare.Closed+=(_,_)=>auxiliaryWindows.Remove(compare);compare.Activate();
    }
}




