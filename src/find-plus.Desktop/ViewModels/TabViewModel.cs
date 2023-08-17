using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using CommunityToolkit.Mvvm.Messaging;
using find_plus.Common.Models;
using find_plus.Desktop.Message;
using find_plus.Desktop.Views.Contents;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;
using System.Windows.Controls;
using static System.Windows.Forms.VisualStyles.VisualStyleElement.Tab;

namespace find_plus.Desktop.ViewModels
{
	public partial class TabViewModel : ObservableObject, IRecipient<AddTabItem>
	{
		public TabViewModel()
		{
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
		(node.Path)
			};
			TabItems.Add(item);
			SelectItem = item;

			Goto(message, item.Content);

		}
		private BaseContentView GetView(string path)
		{
			var fileExtension = Path.GetExtension(path);
			switch (fileExtension.ToLower())
			{
				case ".pdf":
					return new PdfViewer(new PdfViewInfo() { Path = path });
				default:
					return new TextViewer(new TextViewInfo() { Path = path });
			}

		}

		private void Goto(AddTabItem message,BaseContentView view)
		{
			if (message.PageNumber > 0)
			{
				view.GoToPage(message.PageNumber);
			}
			if (message.LineNumber > 0)
			{
				view.GoToLine(message.LineNumber);
			}
		}
	}
}
