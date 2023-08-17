using CommunityToolkit.Mvvm.Messaging;
using find_plus.Common.Models;
using find_plus.Common.Search;
using find_plus.Desktop.Message;
using find_plus.Desktop.ViewModels;
using Microsoft.Extensions.DependencyInjection;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Navigation;
using System.Windows.Shapes;

namespace find_plus.Desktop.Views.Navi
{
    /// <summary>
    /// SearchView.xaml 的交互逻辑
    /// </summary>
    public partial class SearchView : BaseView
    {
        public SearchView()
        {
            InitializeComponent();
            DataContext = App.Current.Services.GetRequiredService<SearchViewModel>();
        }

		private void SfTreeView_ItemDoubleTapped(object sender, Syncfusion.UI.Xaml.TreeView.ItemDoubleTappedEventArgs e)
		{
			if (e.Node.Content is SearchMatch match)
			{
                WeakReferenceMessenger.Default.Send(new AddTabItem(new FileTreeItem(match.FullPath, true))
                {
                    LineNumber = match.LineNumber,
                    PageNumber=match.PageNumber,
                }) ;
			}
		}
	}
}
