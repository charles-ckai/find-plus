using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Messaging;
using find_plus.Desktop.Message;
using find_plus.Desktop.Models;
using find_plus.Desktop.Views.Contents;
using Syncfusion.Windows.Edit;
using System;
using System.CodeDom;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows.Controls;
using static System.Windows.Forms.VisualStyles.VisualStyleElement.Tab;

namespace find_plus.Desktop.ViewModels
{
	public partial class TabViewModel : ObservableObject, IRecipient<AddTabItem>
	{

		private ObservableCollection<TabItemInfo> tabItems;

		public ObservableCollection<TabItemInfo> TabItems
		{
			get => tabItems;
			set => SetProperty(ref tabItems, value);
		}

		[ObservableProperty]
		public TabItemInfo selectTab;
	

        public TabViewModel()
        {
			TabItems = new ObservableCollection<TabItemInfo>();
			WeakReferenceMessenger.Default.Register(this);
		}
        public void Receive(AddTabItem message)
		{
			var node = message.Value;
			if (node == null) return;

			var tabItem = TabItems.FirstOrDefault(x => x.Header.Path == node.Path);

			if (tabItem != null)
			{
				SelectTab = tabItem;
				return;

			}
			var item = new TabItemInfo()
			{
				Header = new TabHeaderInfo
				{
					Icon = "Document",

					Path = node.Path,
					Title = node.Name
				},
				Content = GetView
			(node.Path)
			};
			TabItems.Add(item);
			SelectTab = item;
		}
		private UserControl GetView(string path)
		{
			var fileExtension = Path.GetExtension(path);
			switch (fileExtension.ToLower())
			{
				case ".pdf":
					return new PdfViewer(new PdfViewInfo() { Path = path });
				default:
					return null;
			}

		}
	}
}
