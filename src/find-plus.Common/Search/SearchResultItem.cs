using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Common.Search
{
	public class SearchResultItem
	{

		public string FullPath { get; set; }

		public string FileName { get; set; }

		public SearchMatchBase Match { get; set; }
	}
}
