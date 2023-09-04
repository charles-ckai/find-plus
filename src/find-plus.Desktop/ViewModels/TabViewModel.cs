using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using CommunityToolkit.Mvvm.Messaging;
using find_plus.Common.Models;
using find_plus.Common.Search;
using find_plus.Desktop.Message;
using find_plus.Desktop.Views.Contents;
using find_plus.Search;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;

namespace find_plus.Desktop.ViewModels
{
	public partial class TabViewModel : ObservableObject, IRecipient<AddTabItem>
	{
		private SearchQueueManage searchQueue;
		public TabViewModel(SearchQueueManage searchQueueManage)
		{
			searchQueue=searchQueueManage;
			TabItems = new ObservableCollection<TabItemInfo>();
			WeakReferenceMessenger.Default.Register(this);
		}

		private ObservableCollection<TabItemInfo> tabItems;

		public ObservableCollection<TabItemInfo> TabItems
		{
			get => tabItems;
			set => SetProperty(ref tabItems, value);
		}

		[ObservableProperty]
		public TabItemInfo selectItem;

		[RelayCommand]
		private void CloseTab(TabItemInfo? tabItemInfo)
		{
			if (tabItemInfo == null) return;
			var index = TabItems.IndexOf(tabItemInfo);
			if (index == -1) return;
			tabItems.RemoveAt(index);
		}
		public void Receive(AddTabItem message)
		{
			var node = message.Value;
			if (node == null) return;

			var tabItem = TabItems.FirstOrDefault(x => x.Header.Path == node.Path);

			if (tabItem != null)
			{
				SelectItem = tabItem;
				Goto(message, tabItem.Content);
				return;
			}

			var item = new TabItemInfo()
			{
				Header = new TabHeaderInfo
				{
					Icon = "File",

					Path = node.Path,
					Title = node.Name
				},
				Content = GetView
		(node.Path, message.SearchMatchs)
			};
			TabItems.Add(item);
			SelectItem = item;

			Goto(message, item.Content);

		}
		private BaseContentView GetView(string path,List<SearchMatchBase> searchMatches)
		{
			var fileExtension = Path.GetExtension(path);
			switch (fileExtension.ToLower())
			{
				case ".pdf":
				
				case ".xls":
				case ".xlsx":
				case ".ppt":
				case ".pptx":
					return new PdfViewer(new PdfViewInfo() { Path = path, Matchs = searchMatches }); 
				case ".doc":
				case ".docx":
					return new DocumentView(new TextViewInfo() { Path = path,SearchParameter= searchQueue.GetParameter(), Matchs = searchMatches });
				default:
					return new TextViewer(new TextViewInfo() { Path = path , Matchs = searchMatches });
			}

		}

		private void Goto(AddTabItem message,BaseContentView view)
		{
			if (message?.CurrentMatch!=null)
			{
				view.GoTo(message.CurrentMatch);
			}
			
		}
	}
}
