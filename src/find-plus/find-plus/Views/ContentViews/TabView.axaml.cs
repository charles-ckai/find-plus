using Avalonia.Controls;
using Avalonia.Markup.Xaml;
using find_plus.Models.Contents;
using find_plus.ViewModels.Content;
using FluentAvalonia.UI.Controls;

namespace find_plus.Views.ContentViews;

public partial class TabView : UserControl
{
    public TabView()
    {
        AvaloniaXamlLoader.Load(this);

        this.DataContext = new TabViewModel();
    }

    private void TabView_TabCloseRequested(FluentAvalonia.UI.Controls.TabView sender, TabViewTabCloseRequestedEventArgs args)
    {
#pragma warning disable CS8604 // 引用类型参数可能为 null。
        (DataContext as TabViewModel)!.RemoveTab(args.Item as TabItemInfo);
#pragma warning restore CS8604 // 引用类型参数可能为 null。
    }


}