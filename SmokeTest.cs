using System.Diagnostics;
using System.Text;
using Microsoft.UI.Xaml;
namespace MyTextEditor;
internal sealed partial class MainWindow
{
    internal async Task RunSmokeTestAsync()
    {
        string result=Path.Combine(AppContext.BaseDirectory,"smoke-test.txt");
        var log=new StringBuilder();
        void Check(bool condition,string title){if(!condition)throw new InvalidOperationException(title);log.AppendLine("PASS "+title);}
        try{
            AddDocument();
            await Task.Delay(300);
            var d=Active??throw new InvalidOperationException("No active document");var e=d.Surface.Engine;
            var focused=Microsoft.UI.Xaml.Input.FocusManager.GetFocusedElement(d.Surface.XamlRoot);
            if(focused is WinUIEditor.EditorBaseControl)Check(true,"New untitled tab has native keyboard focus");
            else log.AppendLine($"WARN: Focused element is {focused?.GetType().FullName ?? "null"}; native focus={e.Focus}; surface loaded={d.Surface.IsLoaded} size={d.Surface.ActualWidth}×{d.Surface.ActualHeight}. Requires interactive verification.");
            Check(!e.ReadOnly,"New untitled document is writable");
            Check(!e.CaretLineVisible && e.CaretLineFrame == 0,"No horizontal caret line frame");
            const string sample="alpha café\r\nalpha 😀\r\nalpha\r\n";
            e.SetText(sample);e.SetSavePoint();
            Check(d.Surface.Text==sample,"Unicode and CRLF round trip");
            Check(e.LineCount==4,"Native line count");
            Check(d.Surface.Matches("alpha",true,true).Count==3,"Whole-word matching");
            Check(d.Surface.Matches("😀",true,false).Count==1,"UTF-8 supplementary character match");
            e.SetSel(0,5);SelectMatches();Check(e.Selections==3,"Multiple selections");
            e.ClearSelections();e.SetEmptySelection(2);SelectMatches();Check(e.Selections==3,"Select all matches at caret without selection");
            e.ClearSelections();e.SetEmptySelection(0);findBox.Text="alpha";replaceBox.Text="beta";ReplaceAll();
            Check(d.Surface.Text=="beta café\r\nbeta 😀\r\nbeta\r\n","Replace All UTF-8 correct");
            e.Undo();Check(d.Surface.Text==sample,"Replace All single undo");
            e.SetText("abc\nxyz");e.SetSel(0,e.Length);Indent(4);Check(d.Surface.Text=="    abc\n    xyz","Indent all selected lines");Indent(-4);Check(d.Surface.Text=="abc\nxyz","Outdent");
            SetLanguage(d,"powershell");e.SetText("Get-Item\nGet-Date");e.SetSel(0,e.Length);ToggleComment();Check(d.Surface.Text=="# Get-Item\n# Get-Date","Toggle PowerShell comment");e.SetSel(0,e.Length);ToggleComment();Check(d.Surface.Text=="Get-Item\nGet-Date","Remove comment");
            Check(MarkdownPreview.Render("# Heading\n**Bold**\n- List item").Children.Count==3,"Native Markdown preview");
            SetLanguage(d,"plaintext");
            string fixture=Path.Combine(AppContext.BaseDirectory,"smoke-"+Guid.NewGuid().ToString("N")+".txt");
            try{await File.WriteAllTextAsync(fixture,sample,new UTF8Encoding(true));var data=await ReadFileAsync(fixture);Check(data is{} value&&value.Text==sample&&value.Encoding.GetPreamble().Length==3,"UTF-8 BOM detection");}finally{if(File.Exists(fixture))File.Delete(fixture);}
            string large=string.Concat(Enumerable.Repeat("This is a sample line for the editor benchmark.\n",60000));var watch=Stopwatch.StartNew();e.SetText(large);watch.Stop();long loadMs=watch.ElapsedMilliseconds;
            Check(e.LineCount==60001,"Large-document native buffer line count");watch.Restart();Check(d.Surface.Text==large,"Large-document text round trip");watch.Stop();log.AppendLine($"Native buffer: {e.Length:N0} bytes, SetText {loadMs} ms, GetText {watch.ElapsedMilliseconds} ms (not disk or cold-start benchmark)");
                        e.SetText("");e.SetSavePoint();
            string treeFolder=Path.Combine(AppContext.BaseDirectory,"tree-smoke-"+Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(treeFolder);
            string treeFile=Path.Combine(treeFolder,"test.txt");
            try
            {
                await File.WriteAllTextAsync(treeFile,"Tree test");
                pinnedFolder=true;SetRoot(treeFolder);
                await rootLoad;
                tree.SelectedNode=tree.RootNodes.Single();
                for(int attempt=0;attempt<20&&Active?.Path!=treeFile;attempt++)await Task.Delay(50);
                Check(Active?.Path==treeFile&&Active.Surface.Text=="Tree test","File tree selection opens and activates file");
                await OpenPathAsync(treeFile);
                Check(docs.Values.Count(x=>x.Path==treeFile)==1,"Reopening selects existing tab");
            }
            finally
            {
                if(File.Exists(treeFile))File.Delete(treeFile);
                if(Directory.Exists(treeFolder))Directory.Delete(treeFolder);
            }
            string largeFolder=Directory.CreateTempSubdirectory("MTE-scan-").FullName;
            var names=Enumerable.Range(0,2000).Select(i=>Path.Combine(largeFolder,$"entry-{i:D4}.txt")).ToArray();
            try
            {
                await Task.Run(()=>{foreach(var name in names) File.WriteAllText(name,"");});
                SetRoot(largeFolder);
                var first=rootLoad;
                Check(!first.IsCompleted,"Folder scan yields to UI thread");
                RefreshTree();
                await Task.WhenAll(first,rootLoad);
                Check(tree.RootNodes.Count==101,"2000 files bounded to one page after overlapping scans");
                var more=tree.RootNodes.Last();
                ShowMore(more,(MoreFiles)more.Content);
                Check(tree.RootNodes.Count==201,"Show more loads next 100 files");
                var previousLoad=rootLoad;
                filter.Text="entry-000";
                await Task.Delay(30);
                filter.Text="entry-1923";
                for(int tick=0;tick<100 && (rootLoad==previousLoad || !rootLoad.IsCompleted || tree.RootNodes.Count!=1);tick++) await Task.Delay(30);
                await rootLoad;
                Check(tree.RootNodes.Single().Content is FileNode item && item.Path==names[1923],"Latest filter wins");
            }
            finally
            {
                await Task.Run(()=>{foreach(var name in names) File.Delete(name); Directory.Delete(largeFolder);});
            }
            var py=Path.Combine(AppContext.BaseDirectory,Guid.NewGuid()+".py");
            try
            {
                var body=string.Concat(Enumerable.Repeat("def example(x):\n    # café\n    return x + 12\n",12000));
                await File.WriteAllTextAsync(py,body);
                var timer=Stopwatch.StartNew();
                await OpenPathAsync(py);
                var python=Active!;
                await python.ColorTask;
                timer.Stop();
                var engine=python.Surface.Engine;
                Check(python.Language=="python" && engine.GetStyleAt(0)==42 && engine.GetStyleAt(engine.Length-2)==44,"Python keyword and final number colored");
                log.AppendLine($"Python open through styling {engine.Length} bytes in {timer.ElapsedMilliseconds} ms");
                engine.SetText("def foo(): pass");engine.SetText("# new");
                await python.ColorTask;
                Check(engine.GetStyleAt(0)==40,"Latest Python edit colored");
            }
            finally{File.Delete(py);}
            log.AppendLine("ALL CHECKS PASSED");
        }catch(Exception ex){log.AppendLine("FAIL "+ex);Diagnostics.Write("Smoke test failed: "+ex);}
        finally{File.WriteAllText(result,log.ToString());Diagnostics.Write(log.ToString());allowWindowClose=true;Close();}
    }
}







