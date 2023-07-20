using Avalonia;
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
        InitializeComponent();
        this.DataContext = new TabViewModel();
	}

	private void TabView_TabCloseRequested(FluentAvalonia.UI.Controls.TabView sender, TabViewTabCloseRequestedEventArgs args)
	{
		(DataContext as TabViewModel)!.RemoveTab(args.Item as TabItemInfo);
	}

	
}