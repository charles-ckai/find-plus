using find_plus.Common.Search;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Common.Models
{
	public class TextViewInfo
	{
		public string Path { get; set; }

		public int InitLine { get; set; }

        public SearchParameter SearchParameter { get; set; }

        public List<SearchMatchBase> Matchs { get; set; }
    }
}
