using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Common.Search
{
	public class SearchResult
	{

        public string FullPath { get; set; }

        public string FileName { get; set; }

        public List<SearchMatch> Matchs { get; set; }
    }
}
