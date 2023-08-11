using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Common.Models
{
	public class FileTreeItem
	{

        public FileTreeItem(string _strFullPath, bool isLeaf = false)
        {
			Path = _strFullPath;
			Name = System.IO.Path.GetFileName(_strFullPath);
			IsLeaf = isLeaf;
		}
        public ObservableCollection<FileTreeItem> Children { get; set; }

        public string Path { get; set; }

        public string Name { get; set; }

        public bool IsLeaf { get; set; }

    }
}
