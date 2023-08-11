using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace find_plus.Desktop.Common.Extension
{
	public class FileTreeExtension
	{

		public static string OpenFolder()
		{
			var folderBrowserDialog = new FolderBrowserDialog();
			folderBrowserDialog.ShowNewFolderButton = false;
			folderBrowserDialog.RootFolder = Environment.SpecialFolder.Personal;
			var result = folderBrowserDialog.ShowDialog();


			if (result == System.Windows.Forms.DialogResult.OK)
			{
				return folderBrowserDialog.SelectedPath;
			}
			return string.Empty;
		}

	}
}
