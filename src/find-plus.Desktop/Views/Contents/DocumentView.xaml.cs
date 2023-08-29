using find_plus.Common.Models;
using Syncfusion.Windows.Controls.RichTextBoxAdv;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Navigation;
using System.Windows.Shapes;

namespace find_plus.Desktop.Views.Contents
{
	/// <summary>
	/// DocumentView.xaml 的交互逻辑
	/// </summary>
	public partial class DocumentView : BaseContentView
	{
		

		public DocumentView(TextViewInfo textViewInfo)
		{
			InitializeComponent();
			richTextBoxAdv.Visibility = Visibility.Collapsed;
			richTextBoxAdv.LoadAsync(textViewInfo.Path);
			richTextBoxAdv.  Loaded += (sender, e) =>
			{
				

				loading.Visibility = Visibility.Collapsed;
				richTextBoxAdv.Visibility = Visibility.Visible;
				
				

			};


		}

		private void RichTextBoxAdv_ApplyTemplateEvent(object? sender, EventArgs e)
		{
			if (richTextBoxAdv.VerticalScrollBar != null)
			{
				richTextBoxAdv.VerticalScrollBar.ValueChanged += (sender, e) =>
				{
					var now = richTextBoxAdv.VerticalScrollBar.Value;
				};

				richTextBoxAdv.VerticalScrollBar.Loaded += (sender, e) =>
				{

					//Task.Run(() => {


					//	Task.Delay(300).Wait();
					//	App.Current.Dispatcher.Invoke(() => {

					//		richTextBoxAdv.VerticalScrollBar.Value = 5500;

					//	});
					//});

				};
				
				

			}


		}
	}
}
