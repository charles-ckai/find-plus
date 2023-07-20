using Avalonia.Controls;
using find_plus.Models.Contents;
using find_plus.Models.Navigates;
using find_plus.Views.ContentViews.Contents;
using find_plus.Views.NavigateViews;
using ReactiveUI;
using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using System.Reactive;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.ViewModels.Content
{
	public class TabViewModel : ReactiveObject
	{
		public TabViewModel()
		{
			AddNewTabItem = ReactiveCommand.Create<Node>((node) =>
			{
				AddTab(node);
			});
			MessageBus.Current.Listen<Node>("FileTreeOpen").InvokeCommand(AddNewTabItem);
			Tabs = new ObservableCollection<TabItemInfo>();


		}
		public ObservableCollection<TabItemInfo> Tabs { get; set; }

		private TabItemInfo selectTab;

		public TabItemInfo SelectTab
		{
			get { return selectTab; }
			set { this.RaiseAndSetIfChanged(ref selectTab, value); }
		}



		public void RemoveTab(TabItemInfo tabItem)
		{
			if (tabItem == null) return;
			var index = Tabs.IndexOf(tabItem);
			if (index <= -1)
				return;
			Tabs.RemoveAt(index);
		}
		public void AddTab(Node node)
		{
			if (node == null) return;

			var tabItem = Tabs.FirstOrDefault(x => x.Header.Path == node.FullPath);

			if(tabItem != null)
			{
				SelectTab=tabItem;
				return;

			}
			var item = new TabItemInfo()
			{
				Header = new TabHeaderInfo
				{
					Icon = "Document",

					Path = node.FullPath,
					Title = node.NodeText
				},
				Content = GetView
			(node.FullPath)
			};
			Tabs.Add(item);
			SelectTab = item;
		}
		public ReactiveCommand<Node, Unit> AddNewTabItem;



		private UserControl GetView(string path)
		{
			return new TextView(path);
		}
	}
}
