using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Models.Navigates
{
	public class Node
	{
		public ObservableCollection<Node> Subs { get; set; }

		public string NodeText { get; }
		public string FullPath { get; }

		public bool IsLeaf { get; set; }

		public Node(string _strFullPath, bool isLeaf = false)
		{
			FullPath = _strFullPath;
			NodeText = Path.GetFileName(_strFullPath);
			IsLeaf = isLeaf;
		}
	}
}
